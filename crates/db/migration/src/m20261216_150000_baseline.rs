use sea_orm_migration::{prelude::*, sea_orm::DbBackend};

use crate::iden::{
    AccountIden, ApiTokenIden, DailyFileDownloadIden, EmailOutboxIden, EmailVerificationTokenIden,
    PackageIden, ReleaseFileIden, ReleaseIden, SessionIden, UserIden, VerificationIden,
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    // SQLite migrations are not transactional by default.
    fn use_transaction(&self) -> Option<bool> {
        Some(true)
    }

    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let types = Types(manager.get_database_backend());
        for table in [
            users(types),
            accounts(types),
            sessions(types),
            verifications(types),
            api_tokens(types),
            packages(types),
            releases(types),
            release_files(types),
            daily_file_downloads(types),
            email_verification_tokens(types),
            email_outbox(types),
        ] {
            manager.create_table(table).await?;
        }
        for index in indexes() {
            manager.create_index(index).await?;
        }
        // The schema builders cannot express triggers or functions.
        for statement in triggers(types.0)? {
            manager
                .get_connection()
                .execute_unprepared(statement)
                .await?;
        }
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "the baseline migration cannot be reverted".to_owned(),
        ))
    }
}

/// Column types and defaults that differ between the two backends.
#[derive(Clone, Copy)]
struct Types(DbBackend);

impl Types {
    fn is_sqlite(self) -> bool {
        self.0 == DbBackend::Sqlite
    }

    fn custom<T: IntoIden>(column: T, sql_type: &'static str) -> ColumnDef {
        let mut column = ColumnDef::new(column);
        column.custom(Alias::new(sql_type));
        column
    }

    fn text<T: IntoIden>(column: T) -> ColumnDef {
        Self::custom(column, "TEXT")
    }

    fn boolean<T: IntoIden>(column: T) -> ColumnDef {
        Self::custom(column, "BOOLEAN")
    }

    fn integer<T: IntoIden>(column: T) -> ColumnDef {
        Self::custom(column, "INTEGER")
    }

    fn uuid<T: IntoIden>(self, column: T) -> ColumnDef {
        Self::custom(column, if self.is_sqlite() { "TEXT" } else { "uuid" })
    }

    fn timestamp<T: IntoIden>(self, column: T) -> ColumnDef {
        Self::custom(
            column,
            if self.is_sqlite() {
                "DATETIME"
            } else {
                "timestamp with time zone"
            },
        )
    }

    /// `NOT NULL DEFAULT CURRENT_TIMESTAMP`.
    fn now<T: IntoIden>(self, column: T) -> ColumnDef {
        let mut column = self.timestamp(column);
        column.not_null().default(Expr::current_timestamp());
        column
    }

    /// Registry timestamps are nullable on SQLite only.
    fn registry_now<T: IntoIden>(self, column: T) -> ColumnDef {
        let mut column = self.timestamp(column);
        if !self.is_sqlite() {
            column.not_null();
        }
        column.default(Expr::current_timestamp());
        column
    }

    fn serial_key<T: IntoIden>(self, column: T) -> ColumnDef {
        let mut column = Self::integer(column);
        if self.is_sqlite() {
            column.primary_key().auto_increment();
        } else {
            column
                .not_null()
                .primary_key()
                .extra("GENERATED ALWAYS AS IDENTITY");
        }
        column
    }

    fn uuid_key<T: IntoIden>(self, column: T) -> ColumnDef {
        let mut column = self.uuid(column);
        column.not_null().primary_key();
        column
    }

    fn false_default(self) -> Expr {
        // The original SQLite registry tables spell this `0`.
        Expr::cust(if self.is_sqlite() { "0" } else { "false" })
    }
}

fn cascade<F, T>(from: F, column: F, to: T, referenced: T) -> ForeignKeyCreateStatement
where
    F: IntoIden + Copy + 'static,
    T: IntoIden + Copy + 'static,
{
    ForeignKey::create()
        .from(from, column)
        .to(to, referenced)
        .on_delete(ForeignKeyAction::Cascade)
        .take()
}

fn users(types: Types) -> TableCreateStatement {
    Table::create()
        .table(UserIden::Table)
        .col(types.uuid_key(UserIden::Id))
        .col(Types::text(UserIden::Name).not_null())
        .col(Types::text(UserIden::Email).not_null().unique_key())
        .col(
            Types::boolean(UserIden::EmailVerified)
                .not_null()
                .default(false),
        )
        .col(types.now(UserIden::CreatedAt))
        .col(types.now(UserIden::UpdatedAt))
        .col(Types::boolean(UserIden::IsAdmin).not_null().default(false))
        .take()
}

fn accounts(types: Types) -> TableCreateStatement {
    Table::create()
        .table(AccountIden::Table)
        .col(types.uuid_key(AccountIden::Id))
        .col(types.uuid(AccountIden::UserId).not_null())
        .col(Types::text(AccountIden::AccountId).not_null())
        .col(Types::text(AccountIden::ProviderId).not_null())
        .col(Types::text(AccountIden::AccessToken))
        .col(Types::text(AccountIden::RefreshToken))
        .col(types.timestamp(AccountIden::AccessTokenExpiresAt))
        .col(types.timestamp(AccountIden::RefreshTokenExpiresAt))
        .col(Types::text(AccountIden::Scope))
        .col(Types::text(AccountIden::IdToken))
        .col(Types::text(AccountIden::Password))
        .col(types.now(AccountIden::CreatedAt))
        .col(types.now(AccountIden::UpdatedAt))
        .foreign_key(&mut cascade(
            AccountIden::Table,
            AccountIden::UserId,
            UserIden::Table,
            UserIden::Id,
        ))
        .take()
}

fn sessions(types: Types) -> TableCreateStatement {
    Table::create()
        .table(SessionIden::Table)
        .col(types.uuid_key(SessionIden::Id))
        .col(types.uuid(SessionIden::UserId).not_null())
        .col(Types::text(SessionIden::Token).not_null().unique_key())
        .col(types.timestamp(SessionIden::ExpiresAt).not_null())
        .col(Types::text(SessionIden::IpAddress))
        .col(Types::text(SessionIden::UserAgent))
        .col(types.now(SessionIden::CreatedAt))
        .col(types.now(SessionIden::UpdatedAt))
        .foreign_key(&mut cascade(
            SessionIden::Table,
            SessionIden::UserId,
            UserIden::Table,
            UserIden::Id,
        ))
        .take()
}

fn verifications(types: Types) -> TableCreateStatement {
    Table::create()
        .table(VerificationIden::Table)
        .col(types.uuid_key(VerificationIden::Id))
        .col(Types::text(VerificationIden::Identifier).not_null())
        .col(Types::text(VerificationIden::Value).not_null())
        .col(types.timestamp(VerificationIden::ExpiresAt).not_null())
        .col(types.timestamp(VerificationIden::CreatedAt))
        .col(types.timestamp(VerificationIden::UpdatedAt))
        .take()
}

fn api_tokens(types: Types) -> TableCreateStatement {
    // SQLite stores this table's JSON and timestamps as TEXT.
    let (json, timestamp, created_default) = if types.is_sqlite() {
        (
            "TEXT",
            "TEXT",
            Expr::cust("strftime('%Y-%m-%dT%H:%M:%fZ', 'now')"),
        )
    } else {
        (
            "jsonb",
            "timestamp with time zone",
            Expr::current_timestamp(),
        )
    };
    Table::create()
        .table(ApiTokenIden::Table)
        .col(types.uuid_key(ApiTokenIden::Id))
        .col(types.uuid(ApiTokenIden::UserId).not_null())
        .col(Types::text(ApiTokenIden::OrgId))
        .col(Types::text(ApiTokenIden::Name).not_null())
        .col(Types::text(ApiTokenIden::TokenPrefix).not_null())
        .col(Types::text(ApiTokenIden::TokenHash).not_null().unique_key())
        .col(Types::custom(ApiTokenIden::Scopes, json).not_null())
        .col(Types::custom(ApiTokenIden::AllowedPackages, json))
        .col(Types::custom(ApiTokenIden::ExpiresAt, timestamp))
        .col(Types::custom(ApiTokenIden::LastUsedAt, timestamp))
        .col(
            Types::custom(ApiTokenIden::CreatedAt, timestamp)
                .not_null()
                .default(created_default),
        )
        .foreign_key(&mut cascade(
            ApiTokenIden::Table,
            ApiTokenIden::UserId,
            UserIden::Table,
            UserIden::Id,
        ))
        .take()
}

fn packages(types: Types) -> TableCreateStatement {
    Table::create()
        .table(PackageIden::Table)
        .col(types.serial_key(PackageIden::Id))
        .col(Types::text(PackageIden::PackageName).not_null())
        .col(
            Types::text(PackageIden::NormalizedName)
                .not_null()
                .unique_key(),
        )
        .col(types.registry_now(PackageIden::CreatedAt))
        .col(types.registry_now(PackageIden::UpdatedAt))
        .take()
}

fn releases(types: Types) -> TableCreateStatement {
    Table::create()
        .table(ReleaseIden::Table)
        .col(types.serial_key(ReleaseIden::Id))
        .col(Types::integer(ReleaseIden::PackageId).not_null())
        .col(Types::text(ReleaseIden::ReleaseVersion).not_null())
        .col(Types::text(ReleaseIden::Summary))
        .col(Types::text(ReleaseIden::DescriptionText))
        .col(Types::text(ReleaseIden::DescriptionContentType))
        .col(Types::text(ReleaseIden::Author))
        .col(Types::text(ReleaseIden::AuthorEmail))
        .col(Types::text(ReleaseIden::License))
        .col(Types::text(ReleaseIden::RequiresPython))
        .col(
            Types::boolean(ReleaseIden::IsYanked)
                .not_null()
                .default(types.false_default()),
        )
        .col(Types::text(ReleaseIden::YankedReason))
        .col(types.registry_now(ReleaseIden::CreatedAt))
        .foreign_key(&mut cascade(
            ReleaseIden::Table,
            ReleaseIden::PackageId,
            PackageIden::Table,
            PackageIden::Id,
        ))
        .index(
            Index::create()
                .unique()
                .col(ReleaseIden::PackageId)
                .col(ReleaseIden::ReleaseVersion),
        )
        .take()
}

fn release_files(types: Types) -> TableCreateStatement {
    let size_type = if types.is_sqlite() {
        "INTEGER"
    } else {
        "bigint"
    };
    Table::create()
        .table(ReleaseFileIden::Table)
        .col(types.serial_key(ReleaseFileIden::Id))
        .col(Types::integer(ReleaseFileIden::ReleaseId).not_null())
        .col(
            Types::text(ReleaseFileIden::FileName)
                .not_null()
                .unique_key(),
        )
        .col(Types::text(ReleaseFileIden::PackageType).not_null())
        .col(Types::text(ReleaseFileIden::PythonVersion).not_null())
        .col(Types::text(ReleaseFileIden::AbiTag))
        .col(Types::text(ReleaseFileIden::PlatformTag))
        .col(Types::custom(ReleaseFileIden::SizeBytes, size_type).not_null())
        .col(Types::text(ReleaseFileIden::Sha256Digest).not_null())
        .col(Types::text(ReleaseFileIden::Md5Digest))
        .col(Types::text(ReleaseFileIden::StoragePath).not_null())
        .col(
            Types::boolean(ReleaseFileIden::HasMetadata)
                .not_null()
                .default(types.false_default()),
        )
        .col(Types::text(ReleaseFileIden::MetadataSha256))
        .col(types.registry_now(ReleaseFileIden::UploadedAt))
        .foreign_key(&mut cascade(
            ReleaseFileIden::Table,
            ReleaseFileIden::ReleaseId,
            ReleaseIden::Table,
            ReleaseIden::Id,
        ))
        .take()
}

fn daily_file_downloads(types: Types) -> TableCreateStatement {
    let mut table = Table::create()
        .table(DailyFileDownloadIden::Table)
        .col(Types::integer(DailyFileDownloadIden::FileId).not_null())
        .col(Types::custom(DailyFileDownloadIden::DownloadDate, "DATE").not_null())
        .col(
            Types::integer(DailyFileDownloadIden::DownloadCount)
                .not_null()
                .default(1),
        )
        .primary_key(
            Index::create()
                .col(DailyFileDownloadIden::FileId)
                .col(DailyFileDownloadIden::DownloadDate),
        )
        .foreign_key(&mut cascade(
            DailyFileDownloadIden::Table,
            DailyFileDownloadIden::FileId,
            ReleaseFileIden::Table,
            ReleaseFileIden::Id,
        ))
        .take();
    if types.is_sqlite() {
        table.extra("WITHOUT ROWID");
    }
    table
}

fn email_verification_tokens(types: Types) -> TableCreateStatement {
    Table::create()
        .table(EmailVerificationTokenIden::Table)
        .col(types.uuid_key(EmailVerificationTokenIden::Id))
        .col(types.uuid(EmailVerificationTokenIden::UserId).not_null())
        .col(Types::text(EmailVerificationTokenIden::Email).not_null())
        .col(
            Types::text(EmailVerificationTokenIden::TokenHash)
                .not_null()
                .unique_key(),
        )
        .col(
            types
                .timestamp(EmailVerificationTokenIden::ExpiresAt)
                .not_null(),
        )
        .col(types.timestamp(EmailVerificationTokenIden::UsedAt))
        .col(types.now(EmailVerificationTokenIden::CreatedAt))
        .foreign_key(&mut cascade(
            EmailVerificationTokenIden::Table,
            EmailVerificationTokenIden::UserId,
            UserIden::Table,
            UserIden::Id,
        ))
        .take()
}

fn email_outbox(types: Types) -> TableCreateStatement {
    Table::create()
        .table(EmailOutboxIden::Table)
        .col(types.uuid_key(EmailOutboxIden::Id))
        .col(Types::text(EmailOutboxIden::Payload).not_null())
        .col(
            Types::text(EmailOutboxIden::IdempotencyKey)
                .not_null()
                .unique_key(),
        )
        .col(Types::text(EmailOutboxIden::Status).not_null().check(
            Expr::col(EmailOutboxIden::Status).is_in([
                "pending",
                "processing",
                "sent",
                "failed",
                "dead_letter",
            ]),
        ))
        .col(
            Types::integer(EmailOutboxIden::AttemptCount)
                .not_null()
                .default(0),
        )
        .col(types.timestamp(EmailOutboxIden::NextAttemptAt).not_null())
        .col(types.timestamp(EmailOutboxIden::ProcessedAt))
        .col(Types::text(EmailOutboxIden::LastError))
        .col(types.timestamp(EmailOutboxIden::LockedUntil))
        .col(types.timestamp(EmailOutboxIden::CreatedAt).not_null())
        .take()
}

fn index<T>(name: &str, table: T, columns: &[T]) -> IndexCreateStatement
where
    T: IntoIden + Copy + 'static,
{
    let mut index = Index::create();
    index.name(name).table(table);
    for column in columns {
        index.col(*column);
    }
    index.take()
}

fn indexes() -> Vec<IndexCreateStatement> {
    let mut provider_account = index(
        "idx_accounts_provider_account_id",
        AccountIden::Table,
        &[AccountIden::ProviderId, AccountIden::AccountId],
    );
    provider_account.unique();

    vec![
        index(
            "idx_sessions_user_id",
            SessionIden::Table,
            &[SessionIden::UserId],
        ),
        index(
            "idx_accounts_user_id",
            AccountIden::Table,
            &[AccountIden::UserId],
        ),
        index(
            "idx_verifications_identifier",
            VerificationIden::Table,
            &[VerificationIden::Identifier],
        ),
        index(
            "idx_packages_normalized",
            PackageIden::Table,
            &[PackageIden::NormalizedName],
        ),
        index(
            "idx_releases_package_id",
            ReleaseIden::Table,
            &[ReleaseIden::PackageId],
        ),
        index(
            "idx_files_release_id",
            ReleaseFileIden::Table,
            &[ReleaseFileIden::ReleaseId],
        ),
        provider_account,
        index(
            "idx_api_tokens_user_id",
            ApiTokenIden::Table,
            &[ApiTokenIden::UserId],
        ),
        index(
            "idx_email_verification_tokens_user_id",
            EmailVerificationTokenIden::Table,
            &[EmailVerificationTokenIden::UserId],
        ),
        index(
            "idx_email_outbox_claim",
            EmailOutboxIden::Table,
            &[
                EmailOutboxIden::Status,
                EmailOutboxIden::NextAttemptAt,
                EmailOutboxIden::LockedUntil,
                EmailOutboxIden::CreatedAt,
            ],
        ),
    ]
}

fn triggers(backend: DbBackend) -> Result<&'static [&'static str], DbErr> {
    match backend {
        DbBackend::Sqlite => Ok(&[
            "CREATE TRIGGER trg_set_updated_at
AFTER UPDATE ON packages
FOR EACH ROW
WHEN NEW.updated_at IS OLD.updated_at
BEGIN
    UPDATE packages SET updated_at = CURRENT_TIMESTAMP
    WHERE id = NEW.id;
END",
            "CREATE TRIGGER trg_release_insert_update_package
AFTER INSERT ON releases
BEGIN
    UPDATE packages
    SET updated_at = CURRENT_TIMESTAMP
    WHERE id = NEW.package_id;
END",
            "CREATE TRIGGER trg_release_update_update_package
AFTER UPDATE ON releases
BEGIN
    UPDATE packages
    SET updated_at = CURRENT_TIMESTAMP
    WHERE id = NEW.package_id;
END",
        ]),
        DbBackend::Postgres => Ok(&[
            "CREATE FUNCTION set_updated_at() RETURNS trigger AS $$
BEGIN
    NEW.updated_at = CURRENT_TIMESTAMP;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql",
            "CREATE TRIGGER trg_set_updated_at
BEFORE UPDATE ON packages
FOR EACH ROW
EXECUTE FUNCTION set_updated_at()",
            "CREATE FUNCTION touch_package_on_release() RETURNS trigger AS $$
BEGIN
    UPDATE packages SET updated_at = CURRENT_TIMESTAMP WHERE id = NEW.package_id;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql",
            "CREATE TRIGGER trg_release_insert_update_package
AFTER INSERT ON releases
FOR EACH ROW
EXECUTE FUNCTION touch_package_on_release()",
            "CREATE TRIGGER trg_release_update_update_package
AFTER UPDATE ON releases
FOR EACH ROW
EXECUTE FUNCTION touch_package_on_release()",
        ]),
        other => Err(DbErr::Migration(format!(
            "unsupported database backend: {other:?}"
        ))),
    }
}
