//! `SeaORM` entities for the schema created by `laks-migration`.

// `DeriveRelation` requires an enum even for entities without relations.
#![allow(clippy::empty_enums)]

pub mod accounts;
pub mod api_tokens;
pub mod daily_file_downloads;
pub mod email_outbox;
pub mod email_verification_tokens;
pub mod packages;
pub mod prelude;
pub mod release_files;
pub mod releases;
pub mod sessions;
pub mod users;
pub mod verifications;
