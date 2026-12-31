# Database Migrations

This directory contains the database migration scripts for the project.

Each migration is defined as a Rust module following the `sea-orm-migration` conventions.
The `Migrator` struct in `lib.rs` aggregates all migrations and applies them in order.

## Generate a new migration file**

```sh
cargo run -- generate newMigrationName
```

## Apply pending migrations

To apply all pending migrations, use the following command:

```sh
cargo run -- up
```

### Apply first N migrations

To apply only the first N pending migrations, use the following command:

```sh
cargo run -- up -n N
```
