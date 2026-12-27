# Email infrastructure

The `laks-email` crate owns typed email messages, rendering, provider ports, outbox
processing, encryption, retries, and dead-letter handling. Bounded contexts depend
only on `EmailSender` and `EmailMessage`; they do not depend on SMTP or templates.

Set `LAKS_EMAIL_OUTBOX_KEY` to a base64-encoded 32-byte AES-GCM key in production.
The key is managed outside the database. Outbox payloads are encrypted in the
database and cleared after successful delivery.

The outbox provides at-least-once processing, not exactly-once delivery. A crash
after provider acceptance and before `sent` is persisted can cause duplicate
provider attempts. Providers should use an idempotency key when supported.
