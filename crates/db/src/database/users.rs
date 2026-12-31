use chrono::{DateTime, Utc};
use laks_common::{email_address::EmailAddress, user_name::UserName};
use laks_entity::{accounts, email_verification_tokens, prelude::*, sessions, users};
use sea_orm::{
    ActiveModelTrait,
    ActiveValue::Set,
    ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, TransactionTrait,
    sea_query::{Expr, OnConflict},
};
use std::str::FromStr;
use uuid::Uuid;

use super::Database;
use crate::{
    error::{DatabaseError, Result},
    provider::UserStore,
    users::{AuthCredentials, OAuthUser, Session, User, UserCreate, UserUpdate},
};

const CREDENTIAL_PROVIDER: &str = "credential";

impl TryFrom<users::Model> for User {
    type Error = DatabaseError;

    fn try_from(model: users::Model) -> Result<Self> {
        Ok(Self {
            id: model.id,
            email: EmailAddress::from_str(&model.email).map_err(|error| {
                DatabaseError::Backend(format!("invalid stored email: {error}"))
            })?,
            name: UserName::from_unchecked(model.name),
            email_verified: model.email_verified,
            created_at: model.created_at.into(),
            updated_at: model.updated_at.into(),
            is_admin: model.is_admin,
        })
    }
}

impl From<sessions::Model> for Session {
    fn from(model: sessions::Model) -> Self {
        Self {
            id: model.id,
            user_id: model.user_id,
            token: model.token,
            expires_at: model.expires_at.into(),
            ip_address: model.ip_address,
            user_agent: model.user_agent,
            created_at: model.created_at.into(),
            updated_at: model.updated_at.into(),
        }
    }
}

#[async_trait::async_trait]
impl UserStore for Database {
    async fn get_user(&self, id: &Uuid) -> Result<User> {
        find_user(&self.db, *id)
            .await?
            .ok_or(DatabaseError::NotFound)
    }

    async fn get_user_by_email(&self, email: &EmailAddress) -> Result<Option<User>> {
        Users::find()
            .filter(users::Column::Email.eq(email.as_ref()))
            .one(&self.db)
            .await?
            .map(User::try_from)
            .transpose()
    }

    async fn get_all_users(&self) -> Result<Vec<User>> {
        Users::find()
            .all(&self.db)
            .await?
            .into_iter()
            .map(User::try_from)
            .collect()
    }

    async fn create_user(&self, user: &UserCreate) -> Result<User> {
        let password_hash = laks_auth::password::hash_password(&user.password)?;
        let user_id = Uuid::now_v7();
        let now = Utc::now();

        let transaction = self.db.begin().await?;
        let created = users::ActiveModel {
            id: Set(user_id),
            name: Set(user.name.to_string()),
            email: Set(user.email.to_string()),
            email_verified: Set(false),
            created_at: Set(now.into()),
            updated_at: Set(now.into()),
            is_admin: Set(user.is_admin),
        }
        .insert(&transaction)
        .await?;
        accounts::ActiveModel {
            id: Set(Uuid::now_v7()),
            user_id: Set(user_id),
            account_id: Set(user_id.to_string()),
            provider_id: Set(CREDENTIAL_PROVIDER.to_owned()),
            password: Set(Some(password_hash)),
            created_at: Set(now.into()),
            updated_at: Set(now.into()),
            ..Default::default()
        }
        .insert(&transaction)
        .await?;
        transaction.commit().await?;

        created.try_into()
    }

    async fn update_user(&self, id: &Uuid, user: &UserUpdate) -> Result<User> {
        let transaction = self.begin_write().await?;
        let old = find_user(&transaction, *id)
            .await?
            .ok_or(DatabaseError::NotFound)?;
        let email_changed = user
            .email
            .as_ref()
            .is_some_and(|email| email.as_ref() != old.email.as_ref());

        let mut update = Users::update_many()
            .col_expr(users::Column::UpdatedAt, Expr::current_timestamp())
            .filter(users::Column::Id.eq(*id));
        if let Some(name) = &user.name {
            update = update.col_expr(users::Column::Name, Expr::value(name.to_string()));
        }
        if let Some(email) = &user.email {
            update = update.col_expr(users::Column::Email, Expr::value(email.to_string()));
        }
        if let Some(is_admin) = user.is_admin {
            update = update.col_expr(users::Column::IsAdmin, Expr::value(is_admin));
        }
        if email_changed {
            update = update.col_expr(users::Column::EmailVerified, Expr::value(false));
        }
        update.exec(&transaction).await?;

        if email_changed {
            EmailVerificationTokens::update_many()
                .col_expr(
                    email_verification_tokens::Column::UsedAt,
                    Expr::current_timestamp(),
                )
                .filter(email_verification_tokens::Column::UserId.eq(*id))
                .filter(email_verification_tokens::Column::UsedAt.is_null())
                .exec(&transaction)
                .await?;
        }

        let updated = find_user(&transaction, *id)
            .await?
            .ok_or(DatabaseError::NotFound)?;
        transaction.commit().await?;
        Ok(updated)
    }

    async fn delete_user(&self, id: &Uuid) -> Result<bool> {
        let result = Users::delete_by_id(*id).exec(&self.db).await?;
        Ok(result.rows_affected > 0)
    }

    async fn no_user_exists(&self) -> Result<bool> {
        Ok(Users::find().one(&self.db).await?.is_none())
    }

    async fn get_auth_credentials_by_email(
        &self,
        email: &EmailAddress,
    ) -> Result<Option<AuthCredentials>> {
        match self.get_user_by_email(email).await? {
            Some(user) => self.get_auth_credentials_by_id(&user.id).await,
            None => Ok(None),
        }
    }

    async fn get_auth_credentials_by_id(&self, id: &Uuid) -> Result<Option<AuthCredentials>> {
        let account = Accounts::find()
            .filter(accounts::Column::UserId.eq(*id))
            .filter(accounts::Column::ProviderId.eq(CREDENTIAL_PROVIDER))
            .filter(accounts::Column::Password.is_not_null())
            .one(&self.db)
            .await?;
        Ok(account.and_then(|account| {
            account.password.map(|password_hash| AuthCredentials {
                user_id: account.user_id,
                account_id: account.id,
                password_hash,
            })
        }))
    }

    async fn get_or_create_oauth_user(
        &self,
        provider_id: &str,
        provider_account_id: &str,
        email: &EmailAddress,
        name: &UserName,
    ) -> Result<OAuthUser> {
        if let Some(user) =
            find_user_by_provider_account(&self.db, provider_id, provider_account_id).await?
        {
            return Ok(OAuthUser::Authenticated(user));
        }

        let transaction = self.db.begin().await?;
        let user_id = Uuid::now_v7();
        let inserted = Users::insert(users::ActiveModel {
            id: Set(user_id),
            name: Set(name.to_string()),
            email: Set(email.to_string()),
            email_verified: Set(true),
            ..Default::default()
        })
        .on_conflict(
            OnConflict::column(users::Column::Email)
                .do_nothing()
                .to_owned(),
        )
        .exec_without_returning(&transaction)
        .await?;
        if inserted == 0 {
            transaction.rollback().await?;
            return Ok(OAuthUser::EmailInUse);
        }

        let inserted = Accounts::insert(accounts::ActiveModel {
            id: Set(Uuid::now_v7()),
            user_id: Set(user_id),
            account_id: Set(provider_account_id.to_owned()),
            provider_id: Set(provider_id.to_owned()),
            ..Default::default()
        })
        .on_conflict(
            OnConflict::columns([accounts::Column::ProviderId, accounts::Column::AccountId])
                .do_nothing()
                .to_owned(),
        )
        .exec_without_returning(&transaction)
        .await?;
        if inserted == 0 {
            transaction.rollback().await?;
            return find_user_by_provider_account(&self.db, provider_id, provider_account_id)
                .await?
                .map(OAuthUser::Authenticated)
                .ok_or_else(|| {
                    DatabaseError::Backend(
                        "OAuth account appeared concurrently but could not be fetched".to_owned(),
                    )
                });
        }

        let user = find_user(&transaction, user_id)
            .await?
            .ok_or(DatabaseError::NotFound)?;
        transaction.commit().await?;
        Ok(OAuthUser::Authenticated(user))
    }

    async fn create_session(
        &self,
        user_id: &Uuid,
        token: &str,
        expires_at: DateTime<Utc>,
        ip_address: Option<&str>,
        user_agent: Option<&str>,
    ) -> Result<Session> {
        let session = sessions::ActiveModel {
            id: Set(Uuid::now_v7()),
            user_id: Set(*user_id),
            token: Set(token.to_owned()),
            expires_at: Set(expires_at.into()),
            ip_address: Set(ip_address.map(str::to_owned)),
            user_agent: Set(user_agent.map(str::to_owned)),
            ..Default::default()
        }
        .insert(&self.db)
        .await?;
        Ok(session.into())
    }

    async fn get_session_by_token(&self, token: &str) -> Result<Option<Session>> {
        // SQLite compares timestamps as text unless converted.
        let unexpired = Expr::cust(if self.is_sqlite() {
            "julianday(expires_at) > julianday('now')"
        } else {
            "expires_at > CURRENT_TIMESTAMP"
        });
        let session = Sessions::find()
            .filter(sessions::Column::Token.eq(token))
            .filter(unexpired)
            .one(&self.db)
            .await?;
        Ok(session.map(Session::from))
    }

    async fn delete_session(&self, id: &Uuid) -> Result<bool> {
        let result = Sessions::delete_by_id(*id).exec(&self.db).await?;
        Ok(result.rows_affected > 0)
    }

    async fn update_password_and_revoke_sessions(
        &self,
        user_id: &Uuid,
        account_id: &Uuid,
        current_password_hash: &str,
        password_hash: &str,
    ) -> Result<bool> {
        let transaction = self.db.begin().await?;
        let result = Accounts::update_many()
            .col_expr(accounts::Column::Password, Expr::value(password_hash))
            .col_expr(accounts::Column::UpdatedAt, Expr::current_timestamp())
            .filter(accounts::Column::Id.eq(*account_id))
            .filter(accounts::Column::UserId.eq(*user_id))
            .filter(accounts::Column::Password.eq(current_password_hash))
            .exec(&transaction)
            .await?;
        if result.rows_affected == 0 {
            transaction.rollback().await?;
            return Ok(false);
        }
        Sessions::delete_many()
            .filter(sessions::Column::UserId.eq(*user_id))
            .exec(&transaction)
            .await?;
        transaction.commit().await?;
        Ok(true)
    }
}

async fn find_user<C: ConnectionTrait>(db: &C, id: Uuid) -> Result<Option<User>> {
    Users::find_by_id(id)
        .one(db)
        .await?
        .map(User::try_from)
        .transpose()
}

async fn find_user_by_provider_account<C: ConnectionTrait>(
    db: &C,
    provider_id: &str,
    provider_account_id: &str,
) -> Result<Option<User>> {
    let account = Accounts::find()
        .filter(accounts::Column::ProviderId.eq(provider_id))
        .filter(accounts::Column::AccountId.eq(provider_account_id))
        .one(db)
        .await?;
    match account {
        Some(account) => find_user(db, account.user_id).await,
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    #[tokio::test]
    async fn oauth_account_is_reused_and_email_collision_is_not_linked()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let database = Database::connect_url("sqlite::memory:").await?;
        let email = EmailAddress::from_str("oauth@example.com")?;
        let name = UserName::new("GitHub User")?;

        let OAuthUser::Authenticated(first) = database
            .get_or_create_oauth_user("github", "123", &email, &name)
            .await?
        else {
            return Err("unexpected email conflict".into());
        };

        let changed_email = EmailAddress::from_str("changed@example.com")?;
        let OAuthUser::Authenticated(repeated) = database
            .get_or_create_oauth_user("github", "123", &changed_email, &name)
            .await?
        else {
            return Err("existing provider account was not found".into());
        };
        assert_eq!(first.id, repeated.id);

        let conflicting_email = database
            .get_or_create_oauth_user("github", "456", &email, &name)
            .await?;
        assert!(matches!(conflicting_email, OAuthUser::EmailInUse));
        Ok(())
    }
}
