use chrono::{DateTime, Utc};
use laks_common::email_address::EmailAddress;
use laks_email::{EmailMessage, EmailTemplate, Locale, outbox::PayloadCipher};
use laks_entity::{email_verification_tokens, prelude::*, users};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, ConnectionTrait, EntityTrait, PaginatorTrait,
    QueryFilter, TransactionTrait, sea_query::Expr,
};
use std::str::FromStr;
use uuid::Uuid;

use super::{Database, outbox::pending_entry};
use crate::{
    email_verification::{EmailVerificationToken, generate_token, hash_token},
    error::{DatabaseError, Result},
    provider::EmailVerificationStore,
};

impl TryFrom<email_verification_tokens::Model> for EmailVerificationToken {
    type Error = DatabaseError;

    fn try_from(model: email_verification_tokens::Model) -> Result<Self> {
        Ok(Self {
            id: model.id,
            user_id: model.user_id,
            email: EmailAddress::from_str(&model.email).map_err(|error| {
                DatabaseError::Backend(format!("invalid stored email: {error}"))
            })?,
            token_hash: model.token_hash,
            expires_at: model.expires_at.into(),
            used_at: model.used_at.map(Into::into),
            created_at: model.created_at.into(),
        })
    }
}

fn new_raw_token() -> Result<String> {
    generate_token().map_err(|error| {
        DatabaseError::Backend(format!(
            "failed to generate secure verification token: {error}"
        ))
    })
}

async fn invalidate_unused<C: ConnectionTrait>(
    db: &C,
    user_id: Uuid,
    now: DateTime<Utc>,
) -> Result<()> {
    EmailVerificationTokens::update_many()
        .col_expr(email_verification_tokens::Column::UsedAt, Expr::value(now))
        .filter(email_verification_tokens::Column::UserId.eq(user_id))
        .filter(email_verification_tokens::Column::UsedAt.is_null())
        .exec(db)
        .await?;
    Ok(())
}

async fn replace_token<C: ConnectionTrait>(
    db: &C,
    id: Uuid,
    user_id: Uuid,
    email: &EmailAddress,
    raw_token: &str,
    expires_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Result<EmailVerificationToken> {
    invalidate_unused(db, user_id, now).await?;
    email_verification_tokens::ActiveModel {
        id: Set(id),
        user_id: Set(user_id),
        email: Set(email.to_string()),
        token_hash: Set(hash_token(raw_token)),
        expires_at: Set(expires_at.into()),
        used_at: Set(None),
        created_at: Set(now.into()),
    }
    .insert(db)
    .await?
    .try_into()
}

#[async_trait::async_trait]
impl EmailVerificationStore for Database {
    async fn issue_verification_token(
        &self,
        user_id: Uuid,
        email: &EmailAddress,
        expires_at: DateTime<Utc>,
    ) -> Result<(String, EmailVerificationToken)> {
        let raw_token = new_raw_token()?;
        let transaction = self.db.begin().await?;
        let token = replace_token(
            &transaction,
            Uuid::now_v7(),
            user_id,
            email,
            &raw_token,
            expires_at,
            Utc::now(),
        )
        .await?;
        transaction.commit().await?;
        Ok((raw_token, token))
    }

    async fn issue_and_enqueue_verification(
        &self,
        user_id: Uuid,
        email: &EmailAddress,
        expires_at: DateTime<Utc>,
        frontend_base_url: &str,
        cipher: &PayloadCipher,
    ) -> Result<(String, EmailVerificationToken)> {
        let raw_token = new_raw_token()?;
        let id = Uuid::now_v7();
        let now = Utc::now();

        let mut verification_url = url::Url::parse(&format!(
            "{}/verify-email",
            frontend_base_url.trim_end_matches('/')
        ))
        .map_err(|error| {
            DatabaseError::Backend(format!("invalid frontend verification URL: {error}"))
        })?;
        verification_url
            .query_pairs_mut()
            .append_pair("token", &raw_token);
        let payload = cipher
            .encrypt(&EmailMessage {
                to: email.clone(),
                locale: Locale::default(),
                template: EmailTemplate::EmailVerification {
                    verification_url: verification_url.to_string(),
                },
            })
            .map_err(|_| {
                DatabaseError::Backend("failed to encrypt email outbox payload".to_owned())
            })?;

        let transaction = self.db.begin().await?;
        let token = replace_token(
            &transaction,
            id,
            user_id,
            email,
            &raw_token,
            expires_at,
            now,
        )
        .await?;
        pending_entry(id, &payload, &format!("email-verification:{id}"), now)
            .insert(&transaction)
            .await?;
        transaction.commit().await?;
        Ok((raw_token, token))
    }

    async fn verify_email_token(&self, raw_token: &str) -> Result<bool> {
        if raw_token.len() != 64 || !raw_token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Ok(false);
        }
        let now = Utc::now();

        // Returning early drops the transaction, which rolls it back.
        let transaction = self.begin_write().await?;
        let Some(token) = EmailVerificationTokens::find()
            .filter(email_verification_tokens::Column::TokenHash.eq(hash_token(raw_token)))
            .one(&transaction)
            .await?
        else {
            return Ok(false);
        };
        if token.used_at.is_some() || now >= token.expires_at {
            return Ok(false);
        }

        let matching_users = Users::find()
            .filter(users::Column::Id.eq(token.user_id))
            .filter(users::Column::Email.eq(token.email.as_str()))
            .count(&transaction)
            .await?;
        if matching_users != 1 {
            return Ok(false);
        }

        let unexpired = if self.is_sqlite() {
            Expr::cust_with_values("julianday(expires_at) > julianday(?)", [now])
        } else {
            email_verification_tokens::Column::ExpiresAt.gt(now)
        };
        let consumed = EmailVerificationTokens::update_many()
            .col_expr(email_verification_tokens::Column::UsedAt, Expr::value(now))
            .filter(email_verification_tokens::Column::Id.eq(token.id))
            .filter(email_verification_tokens::Column::UsedAt.is_null())
            .filter(unexpired)
            .exec(&transaction)
            .await?;
        if consumed.rows_affected != 1 {
            return Ok(false);
        }
        invalidate_unused(&transaction, token.user_id, now).await?;

        let activated = Users::update_many()
            .col_expr(users::Column::EmailVerified, Expr::value(true))
            .col_expr(users::Column::UpdatedAt, Expr::value(now))
            .filter(users::Column::Id.eq(token.user_id))
            .filter(users::Column::Email.eq(token.email.as_str()))
            .exec(&transaction)
            .await?;
        if activated.rows_affected != 1 {
            return Ok(false);
        }

        transaction.commit().await?;
        Ok(true)
    }
}
