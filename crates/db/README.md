# `laks-db`

`laks-db` is the persistence crate for Laks, supporting SQLite and PostgreSQL
through [SeaORM](https://github.com/SeaQL/sea-orm). The application accesses it
through the `DatabaseProvider` trait in [`src/provider.rs`](./src/provider.rs).

| Crate                        | Contents                              |
| ---------------------------- | ------------------------------------- |
| `laks-db` (this directory)   | Provider traits and `Database`        |
| [`entity/`](./entity/)       | SeaORM entities                       |
| [`migration/`](./migration/) | SeaORM migrations for both backends   |

## Create a PostgreSQL Database

```sh
docker run -d \
  --name postgres17 \
  -e POSTGRES_USER=laks \  
  -e POSTGRES_PASSWORD=lakspwd \   
  -e POSTGRES_DB=laks \
  -p 127.0.0.1:5432:5432 \
  -v pgdata17:/var/lib/postgresql/data \
  postgres:17
```

## Identity persistence

The identity schema uses `users`, `sessions`, `accounts`, and `verifications`.
Email and password-reset flows still need a mail delivery integration before
they can issue usable verification links.

## Migrations

Migrations are written once, in Rust, in [`migration/src/`](./migration/src/)
and run automatically on startup. SeaORM records applied migrations in
`seaql_migrations`. Do not edit a migration that has already been applied to a
database; add a new one and register it in the `Migrator`.

> [!IMPORTANT]
> Databases created by the earlier SQLx migrations cannot be upgraded. Start
> with a fresh database.

## Testing

Tests run against SQLite by default. Set `TEST_DATABASE_URL` to a PostgreSQL URL
to run the repository tests against PostgreSQL as well.
