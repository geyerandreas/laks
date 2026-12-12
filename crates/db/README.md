# `laks-db`

`laks-db` is the SQLite persistence crate for Laks. It provides database
operations for users and Python packages, and manages the schema with
[SQLx](https://github.com/transact-rs/sqlx) migrations.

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
