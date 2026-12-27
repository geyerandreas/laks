mod auth;
mod identity_service;
mod openapi;
mod registry;
mod routes;
mod token_auth;

use std::{
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use laks_appstate::AppState;
use laks_db::users::{User, UserCreate, create};
use laks_email::{
    EmailProvider, EmailSender, outbox::PayloadCipher, provider::ResendEmailProvider,
    provider::SmtpEmailProvider, renderer::SimpleTemplateRenderer, sender::EmailSenderService,
    worker::EmailWorker,
};
use laks_settings::{
    cli::ResolvedSettings,
    database::DbPool,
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

pub async fn run_server(settings: ResolvedSettings) {
    run_server_inner(settings, None).await;
}

pub async fn run_server_with_listener(
    settings: ResolvedSettings,
    listener: tokio::net::TcpListener,
) {
    run_server_inner(settings, Some(listener)).await;
}

async fn run_server_inner(settings: ResolvedSettings, listener: Option<tokio::net::TcpListener>) {
    init_tracing(&settings.settings.log);

    if let Err(error) = settings.settings.oauth2.validate() {
        tracing::error!(%error, "Invalid OAuth2 configuration");
        return;
    }

    let storage = init_storage(&settings);
    let oauth2 = settings.settings.oauth2.clone();
    let email_verification = settings.settings.email_verification.clone();
    if !email_verification.is_valid() {
        tracing::error!("Invalid email verification configuration");
        return;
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

    let db_pool = settings
        .settings
        .database
        .connect()
        .await
        .expect("successful database connect");

    laks_db::migrate(&db_pool)
        .await
        .expect("successful database migration");

    let email_outbox_cipher = PayloadCipher::from_env()
        .or_else(|| email_provider.is_none().then(PayloadCipher::generate));

    if email_provider.is_some() && email_outbox_cipher.is_none() {
        tracing::error!(
            "Email delivery is configured but LAKS_EMAIL_OUTBOX_KEY is missing or invalid; email outbox worker will not start"
        );
    }

    if laks_db::users::no_user_exists(&db_pool)
        .await
        .expect("users table should be searchable")
    {
        add_initial_admin_account(&db_pool, settings.settings.setup)
            .await
            .expect("initial admin account should be created");
    }

    let state = Arc::new(AppState {
        pool: db_pool.clone(),
        storage,
        oauth2,
        email_verification,
        resend_limiter: laks_appstate::VerificationRateLimiter::default(),
        email_outbox_cipher: email_outbox_cipher.clone(),
    });

    let (email_shutdown_tx, email_shutdown_rx) = tokio::sync::watch::channel(false);
    if let (Some(provider), Some(cipher)) = (email_provider, email_outbox_cipher) {
        let renderer = std::sync::Arc::new(SimpleTemplateRenderer);
        let sender: std::sync::Arc<dyn EmailSender> =
            std::sync::Arc::new(EmailSenderService::new(renderer, provider));
        let worker = EmailWorker::new(db_pool.clone(), sender, cipher);
        tokio::spawn(async move {
            worker.run(email_shutdown_rx).await;
        });
    }

    let app = routes::create_router(state);

    let listener = match listener {
        Some(listener) => listener,
        None => {
            let address = SocketAddr::from(settings.settings.local);
            tokio::net::TcpListener::bind(address)
                .await
                .unwrap_or_else(|_| panic!("Failed to bind to address: {address}"))
        }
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

pub async fn add_initial_admin_account(pool: &DbPool, user: Setup) -> laks_db::error::Result<User> {
    create(pool, &UserCreate::from(user)).await
}
