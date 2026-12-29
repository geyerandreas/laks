//! Persistence for Laks. The application talks to [`DatabaseProvider`]; [`Database`]
//! implements it with `SeaORM` on SQLite and PostgreSQL.

mod database;
pub mod email_verification;
pub mod error;
mod provider;
pub mod registry;
pub mod tokens;
pub mod users;

pub use database::Database;
pub use provider::{
    DatabaseProvider, EmailVerificationStore, RegistryStore, TokenStore, UserStore,
};
