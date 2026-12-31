use chrono::{DateTime, Utc};
use laks_entity::{api_tokens, prelude::*};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, Condition, EntityTrait, QueryFilter,
    QueryOrder, sea_query::Expr,
};
use uuid::Uuid;

use super::Database;
use crate::{
    error::Result,
    provider::TokenStore,
    tokens::{ApiToken, CreateToken},
};

impl From<api_tokens::Model> for ApiToken {
    fn from(model: api_tokens::Model) -> Self {
        Self {
            id: model.id,
            user_id: model.user_id,
            org_id: model.org_id,
            name: model.name,
            token_prefix: model.token_prefix,
            token_hash: model.token_hash,
            scopes: model.scopes.0,
            allowed_packages: model.allowed_packages.map(|packages| packages.0),
            expires_at: model.expires_at.map(Into::into),
            last_used_at: model.last_used_at.map(Into::into),
            created_at: model.created_at.into(),
        }
    }
}

#[async_trait::async_trait]
impl TokenStore for Database {
    async fn create_token(&self, request: CreateToken<'_>) -> Result<ApiToken> {
        let token = api_tokens::ActiveModel {
            id: Set(Uuid::now_v7()),
            user_id: Set(*request.user_id),
            name: Set(request.name.to_owned()),
            token_prefix: Set(request.token_prefix.to_owned()),
            token_hash: Set(request.token_hash.to_owned()),
            scopes: Set(api_tokens::StringList(request.scopes)),
            allowed_packages: Set(request.allowed_packages.map(api_tokens::StringList)),
            expires_at: Set(request.expires_at.map(Into::into)),
            ..Default::default()
        }
        .insert(&self.db)
        .await?;
        Ok(token.into())
    }

    async fn list_tokens_by_user(&self, user_id: &Uuid) -> Result<Vec<ApiToken>> {
        let tokens = ApiTokens::find()
            .filter(api_tokens::Column::UserId.eq(*user_id))
            .order_by_desc(api_tokens::Column::CreatedAt)
            .order_by_desc(api_tokens::Column::Id)
            .all(&self.db)
            .await?;
        Ok(tokens.into_iter().map(ApiToken::from).collect())
    }

    async fn get_token_by_hash(&self, token_hash: &str) -> Result<Option<ApiToken>> {
        let unexpired = Expr::cust(if self.is_sqlite() {
            "julianday(expires_at) > julianday('now')"
        } else {
            "expires_at > CURRENT_TIMESTAMP"
        });
        let token = ApiTokens::find()
            .filter(api_tokens::Column::TokenHash.eq(token_hash))
            .filter(
                Condition::any()
                    .add(api_tokens::Column::ExpiresAt.is_null())
                    .add(unexpired),
            )
            .one(&self.db)
            .await?;
        Ok(token.map(ApiToken::from))
    }

    async fn touch_token(&self, id: &Uuid, last_used_at: DateTime<Utc>) -> Result<()> {
        ApiTokens::update_many()
            .col_expr(api_tokens::Column::LastUsedAt, Expr::value(last_used_at))
            .filter(api_tokens::Column::Id.eq(*id))
            .exec(&self.db)
            .await?;
        Ok(())
    }

    async fn delete_token_by_user(&self, id: &Uuid, user_id: &Uuid) -> Result<bool> {
        let result = ApiTokens::delete_many()
            .filter(api_tokens::Column::Id.eq(*id))
            .filter(api_tokens::Column::UserId.eq(*user_id))
            .exec(&self.db)
            .await?;
        Ok(result.rows_affected > 0)
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use laks_common::{email_address::EmailAddress, user_name::UserName};

    use super::*;
    use crate::{UserStore, users::UserCreate};

    #[tokio::test]
    async fn token_lifecycle_stores_hash_and_rejects_expired_or_revoked_tokens()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let database = Database::connect_url("sqlite::memory:").await?;
        let user_id = database
            .create_user(&UserCreate {
                name: UserName::new("Token User")?,
                email: EmailAddress::new_unchecked("token@example.com"),
                password: "password".to_owned(),
                is_admin: false,
            })
            .await?
            .id;
        let request = |token_hash, expires_at| CreateToken {
            user_id: &user_id,
            name: "CI",
            token_prefix: "pypi_tok_ab",
            token_hash,
            scopes: vec!["packages:publish".to_owned()],
            allowed_packages: None,
            expires_at: Some(expires_at),
        };

        let created = database
            .create_token(request("digest", Utc::now() + Duration::days(30)))
            .await?;
        assert_eq!(created.token_hash, "digest");
        let found = database.get_token_by_hash("digest").await?;
        assert_eq!(found.map(|token| token.id), Some(created.id));
        assert_eq!(database.list_tokens_by_user(&user_id).await?.len(), 1);
        database.touch_token(&created.id, Utc::now()).await?;
        assert!(
            database
                .get_token_by_hash("digest")
                .await?
                .is_some_and(|token| token.last_used_at.is_some())
        );

        let expired = database
            .create_token(request("expired-digest", Utc::now() - Duration::days(1)))
            .await?;
        assert!(
            database
                .get_token_by_hash("expired-digest")
                .await?
                .is_none()
        );

        assert!(
            !database
                .delete_token_by_user(&created.id, &Uuid::now_v7())
                .await?
        );
        assert!(database.delete_token_by_user(&created.id, &user_id).await?);
        assert!(database.get_token_by_hash("digest").await?.is_none());
        assert!(database.delete_token_by_user(&expired.id, &user_id).await?);
        Ok(())
    }
}
