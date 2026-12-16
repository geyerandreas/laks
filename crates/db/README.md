# `laks-db`

`laks-db` is the SQLite persistence crate for Laks. It provides database
operations for users and Python packages, and manages the schema with
[SQLx](https://github.com/transact-rs/sqlx) migrations.

## Identity persistence

The identity schema uses `users`, `sessions`, `accounts`, and `verifications`.
Existing integer user IDs are preserved as their decimal text representation;
`is_admin` and API tokens are retained. Existing password hashes move into
credential-provider account rows. The previous application used stateless JWTs
and had no persisted active sessions, so those tokens are not migrated and are
no longer accepted after the migration. Email and password-reset flows still
need a mail delivery integration before they can issue usable verification
links.

## Migrations

Migration files live in [`migrations/`](./migrations/). They are embedded into
the crate at compile time, so add a new migration file and rebuild the
application for it to be picked up. Migrations are applied in order and tracked
by SQLx. Do not edit a migration that has already been applied to a database;
add another migration to make subsequent schema changes.

```sh
sqlx migrate add add_example_table --source crates/db/migrations
sqlx migrate info --source crates/db/migrations
sqlx migrate run --source crates/db/migrations
```

For SQLx CLI options and migration details, see the
[SQLx documentation](https://github.com/transact-rs/sqlx).
