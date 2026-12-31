use chrono::{DateTime, Duration, Utc};
use laks_email::{
    EmailError,
    outbox::{EmailOutboxEntry, EmailOutboxStore},
};
use laks_entity::{email_outbox, prelude::*};
use sea_orm::{
    ActiveValue::Set,
    ColumnTrait, Condition, EntityTrait, ExprTrait, QueryFilter,
    sea_query::{Expr, OnConflict, Order, Query},
};
use uuid::Uuid;

use super::Database;

const PENDING: &str = "pending";
const PROCESSING: &str = "processing";
const SENT: &str = "sent";
const DEAD_LETTER: &str = "dead_letter";

pub(super) fn pending_entry(
    id: Uuid,
    payload: &str,
    idempotency_key: &str,
    now: DateTime<Utc>,
) -> email_outbox::ActiveModel {
    email_outbox::ActiveModel {
        id: Set(id),
        payload: Set(payload.to_owned()),
        idempotency_key: Set(idempotency_key.to_owned()),
        status: Set(PENDING.to_owned()),
        attempt_count: Set(0),
        next_attempt_at: Set(now.into()),
        processed_at: Set(None),
        last_error: Set(None),
        locked_until: Set(None),
        created_at: Set(now.into()),
    }
}

fn entry(model: email_outbox::Model) -> EmailOutboxEntry {
    EmailOutboxEntry {
        id: model.id,
        payload: model.payload,
        status: model.status,
        attempt_count: model.attempt_count.into(),
        next_attempt_at: model.next_attempt_at.into(),
        processed_at: model.processed_at.map(Into::into),
        last_error: model.last_error,
        locked_until: model.locked_until.map(Into::into),
        created_at: model.created_at.into(),
    }
}

#[async_trait::async_trait]
impl EmailOutboxStore for Database {
    async fn enqueue_email(
        &self,
        payload: &str,
        idempotency_key: &str,
    ) -> Result<Uuid, EmailError> {
        let id = Uuid::now_v7();
        EmailOutbox::insert(pending_entry(id, payload, idempotency_key, Utc::now()))
            .on_conflict(
                OnConflict::column(email_outbox::Column::IdempotencyKey)
                    .do_nothing()
                    .to_owned(),
            )
            .exec_without_returning(&self.db)
            .await
            .map_err(|_| EmailError::Database)?;
        Ok(id)
    }

    async fn claim_email(&self, lease: Duration) -> Result<Option<EmailOutboxEntry>, EmailError> {
        let now = Utc::now();
        let lease_until = now.checked_add_signed(lease).ok_or(EmailError::Database)?;
        let due = Condition::any()
            .add(
                Condition::all()
                    .add(email_outbox::Column::Status.eq(PENDING))
                    .add(email_outbox::Column::NextAttemptAt.lte(now)),
            )
            .add(
                Condition::all()
                    .add(email_outbox::Column::Status.eq(PROCESSING))
                    .add(email_outbox::Column::LockedUntil.lte(now)),
            );
        let oldest_due = Query::select()
            .column(email_outbox::Column::Id)
            .from(EmailOutbox)
            .cond_where(due)
            .order_by(email_outbox::Column::CreatedAt, Order::Asc)
            .limit(1)
            .to_owned();

        let claimed = EmailOutbox::update_many()
            .col_expr(email_outbox::Column::Status, Expr::value(PROCESSING))
            .col_expr(
                email_outbox::Column::AttemptCount,
                Expr::col(email_outbox::Column::AttemptCount).add(1),
            )
            .col_expr(email_outbox::Column::LockedUntil, Expr::value(lease_until))
            .filter(
                Expr::col(email_outbox::Column::Id)
                    .eq(Expr::SubQuery(None, Box::new(oldest_due.into()))),
            )
            .exec_with_returning(&self.db)
            .await
            .map_err(|_| EmailError::Database)?;
        Ok(claimed.into_iter().next().map(entry))
    }

    async fn mark_email_sent(&self, id: Uuid) -> Result<(), EmailError> {
        EmailOutbox::update_many()
            .col_expr(email_outbox::Column::Status, Expr::value(SENT))
            .col_expr(email_outbox::Column::ProcessedAt, Expr::value(Utc::now()))
            .col_expr(email_outbox::Column::Payload, Expr::value(""))
            .col_expr(email_outbox::Column::LastError, Expr::value(None::<String>))
            .col_expr(
                email_outbox::Column::LockedUntil,
                Expr::value(None::<DateTime<Utc>>),
            )
            .filter(email_outbox::Column::Id.eq(id))
            .exec(&self.db)
            .await
            .map_err(|_| EmailError::Database)?;
        Ok(())
    }

    async fn mark_email_retry(
        &self,
        id: Uuid,
        next_attempt_at: DateTime<Utc>,
        error: &str,
        dead_letter: bool,
    ) -> Result<(), EmailError> {
        EmailOutbox::update_many()
            .col_expr(
                email_outbox::Column::Status,
                Expr::value(if dead_letter { DEAD_LETTER } else { PENDING }),
            )
            .col_expr(
                email_outbox::Column::NextAttemptAt,
                Expr::value(next_attempt_at),
            )
            .col_expr(email_outbox::Column::LastError, Expr::value(error))
            .col_expr(
                email_outbox::Column::LockedUntil,
                Expr::value(None::<DateTime<Utc>>),
            )
            .col_expr(
                email_outbox::Column::ProcessedAt,
                Expr::value(dead_letter.then(Utc::now)),
            )
            .filter(email_outbox::Column::Id.eq(id))
            .exec(&self.db)
            .await
            .map_err(|_| EmailError::Database)?;
        Ok(())
    }
}
