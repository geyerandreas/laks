mod auth;
mod identity_service;
mod openapi;
mod package;
mod registry;
mod routes;
mod token_auth;

use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use laks_appstate::AppState;
use laks_db::{
    Database, DatabaseProvider, UserStore,
    users::{User, UserCreate},
};
use laks_email::{
    EmailProvider, EmailSender, outbox::PayloadCipher, provider::ResendEmailProvider,
    provider::SmtpEmailProvider, renderer::SimpleTemplateRenderer, sender::EmailSenderService,
    worker::EmailWorker,
};
use laks_settings::{
    cli::ResolvedSettings,
    log::{Log, LogFormat},
    mail::{Mail, MailProvider, MailTls},
    settings::Toggle,
    setup::Setup,
};
use laks_storage::file::FileStorage;
use lettre::{
    AsyncSmtpTransport, Tokio1Executor, message::Mailbox,
    transport::smtp::authentication::Credentials,
};
use tracing::{error, info, trace};
use tracing_subscriber::fmt::format;

/// Default path settings persist to when the server is started without an
/// explicit `--config`/`-c` file (i.e. running purely on in-memory defaults).
const DEFAULT_CONFIG_PATH: &str = "config.toml";

pub async fn run_server(settings: ResolvedSettings) -> bool {
    run_server_inner(settings, None).await
}

pub async fn run_server_with_listener(
    settings: ResolvedSettings,
    listener: tokio::net::TcpListener,
) -> bool {
    run_server_inner(settings, Some(listener)).await
}

async fn run_server_inner(
    settings: ResolvedSettings,
    listener: Option<tokio::net::TcpListener>,
) -> bool {
    init_tracing(&settings.settings.log);

    if let Err(error) = settings.settings.oauth2.validate() {
        tracing::error!(%error, "Invalid OAuth2 configuration");
        return false;
    }

    let storage = init_storage(&settings);
    let oauth2 = settings.settings.oauth2.clone();
    let email_verification = settings.settings.email_verification.clone();
    if !email_verification.is_valid() {
        tracing::error!("Invalid email verification configuration");
        return false;
    }

    let email_provider = settings
        .settings
        .mail
        .as_ref()
        .and_then(Toggle::active)
        .and_then(|mail_settings| {
            Mail::from_settings(mail_settings)
                .expect("mail settings should be valid")
                .map(init_email_provider)
        });

    let (database_config, database_env_overrides) = match settings.settings.database.resolve_env() {
        Ok(resolved) => resolved,
        Err(error) => {
            tracing::error!(%error, "Invalid database environment configuration");
            return false;
        }
    };
    if let Err(error) = database_config.validate() {
        tracing::error!(%error, "Invalid database configuration");
        return false;
    }

    let config_path = settings
        .config_path
        .clone()
        .unwrap_or_else(|| PathBuf::from(DEFAULT_CONFIG_PATH));
    let persisted_database_config = settings.settings.database.clone();

    let database = match Database::connect(&database_config).await {
        Ok(database) => Arc::new(database),
        Err(error) => {
            tracing::error!(%error, "Failed to connect to or migrate the database");
            return false;
        }
    };

    let email_outbox_cipher = PayloadCipher::from_env()
        .or_else(|| email_provider.is_none().then(PayloadCipher::generate));

    if email_provider.is_some() && email_outbox_cipher.is_none() {
        tracing::error!(
            "Email delivery is configured but LAKS_EMAIL_OUTBOX_KEY is missing or invalid; email outbox worker will not start"
        );
    }

    match database.no_user_exists().await {
        Ok(true) => {
            if let Err(error) =
                add_initial_admin_account(database.as_ref(), settings.settings.setup).await
            {
                tracing::error!(%error, "Failed to create the initial administrator account");
                return false;
            }
        }
        Ok(false) => {}
        Err(error) => {
            tracing::error!(%error, "Failed to check whether an administrator account exists");
            return false;
        }
    }

    let database_settings = Arc::new(laks_appstate::DatabaseSettingsState {
        config_path,
        active: database_config.clone(),
        env_overrides: database_env_overrides,
        persisted: tokio::sync::RwLock::new(laks_appstate::PersistedDatabaseConfig {
            config: persisted_database_config,
            restart_required: false,
        }),
    });

    let state = Arc::new(AppState {
        database: database.clone(),
        storage,
        oauth2,
        email_verification,
        resend_limiter: laks_appstate::VerificationRateLimiter::default(),
        email_outbox_cipher: email_outbox_cipher.clone(),
        database_settings,
        proxy: settings.settings.proxy.is_some_and(|p| p.is_enabled()),
    });

    let (email_shutdown_tx, email_shutdown_rx) = tokio::sync::watch::channel(false);
    if let (Some(provider), Some(cipher)) = (email_provider, email_outbox_cipher) {
        let renderer = std::sync::Arc::new(SimpleTemplateRenderer);
        let sender: std::sync::Arc<dyn EmailSender> =
            std::sync::Arc::new(EmailSenderService::new(renderer, provider));
        let worker = EmailWorker::new(database, sender, cipher);
        tokio::spawn(async move {
            worker.run(email_shutdown_rx).await;
        });
    }

    let app = routes::create_router(state);

    let listener = if let Some(listener) = listener {
        listener
    } else {
        let address = SocketAddr::from(settings.settings.local);
        tokio::net::TcpListener::bind(address)
            .await
            .unwrap_or_else(|_| panic!("Failed to bind to address: {address}"))
    };
    let address = listener
        .local_addr()
        .unwrap_or_else(|error| panic!("Failed to determine bound address: {error}"));
    info!("The server has been started on http://{address}");

    let shutdown = Arc::new(AtomicBool::new(false));
    let shutdown_clone = shutdown.clone();
    let email_shutdown_tx_clone = email_shutdown_tx.clone();

    let shutdown_signal = async move {
        #[cfg(unix)]
        {
            let mut sigterm =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                    .expect("failed to install SIGTERM handler");

            tokio::select! {
                _ = tokio::signal::ctrl_c() => {
                    trace!("SIGINT received, initiating graceful shutdown...");
                }
                _ = sigterm.recv() => {
                    trace!("SIGTERM received, initiating graceful shutdown...");
                }
            }
        }
        #[cfg(not(unix))]
        {
            tokio::signal::ctrl_c()
                .await
                .expect("failed to install Ctrl+C handler");
            trace!("SIGINT received, initiating graceful shutdown...");
        }

        shutdown_clone.store(true, Ordering::SeqCst);
        let _ = email_shutdown_tx_clone.send(true);
    };

    let server = axum::serve(listener, app).with_graceful_shutdown(shutdown_signal);

    if let Err(e) = server.await {
        error!("Server error: {e}");
    }

    info!("Server has shut down gracefully");
    true
}

fn init_tracing(log: &Log) {
    let builder = tracing_subscriber::fmt().with_env_filter(format!(
        "{},mio::poll=error,want=error,sqlx::query=error,sqlx::postgres=warn,\
                sea_orm_migration=warn,cargo=error,globset=warn,\
                hyper=warn,_=warn,reqwest=warn,tower_http={},\
                object_store::aws::builder=error,h2=error",
        log.level, log.level_web_server
    ));

    match log.format {
        LogFormat::Compact => builder.event_format(format().compact()).init(),
        LogFormat::Pretty => builder.event_format(format().pretty()).init(),
        LogFormat::Json => builder.event_format(format().json()).init(),
    }
}

fn init_storage(settings: &ResolvedSettings) -> FileStorage {
    FileStorage::new(&settings.settings.registry.data_directory)
        .expect("the file storage should be created successfully")
}

fn init_email_provider(settings: Mail) -> Arc<dyn EmailProvider> {
    match settings.provider {
        MailProvider::Resend { from, api_key } => Arc::new(ResendEmailProvider::new(api_key, from)),
        MailProvider::Smtp(smtp) | MailProvider::AwsSesSmtp(smtp) => {
            let mut transport = match smtp.tls() {
                MailTls::None => {
                    AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&smtp.host)
                }
                MailTls::StartTls => {
                    AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&smtp.host)
                        .expect("mail host should be valid for STARTTLS")
                }
                MailTls::Smtps => AsyncSmtpTransport::<Tokio1Executor>::relay(&smtp.host)
                    .expect("mail host should be valid for SMTPS"),
            }
            .port(smtp.port);
            if smtp.authentication() {
                transport = transport.credentials(Credentials::new(
                    smtp.username().to_owned(),
                    smtp.password().to_owned(),
                ));
            }
            Arc::new(SmtpEmailProvider::new(
                transport.build(),
                Mailbox::new(
                    None,
                    smtp.from
                        .as_str()
                        .parse()
                        .expect("validated sender address should parse"),
                ),
            ))
        }
    }
}

pub async fn add_initial_admin_account(
    database: &dyn DatabaseProvider,
    user: Setup,
) -> laks_db::error::Result<User> {
    database.create_user(&UserCreate::from(user)).await
}
