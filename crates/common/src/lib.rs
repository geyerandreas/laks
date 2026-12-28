pub mod bounded_string;
pub mod email_address;
pub mod normalized_name;
pub mod user_name;
pub mod version;

pub use normalized_name::NormalizedName;
pub use version::{Version, VersionSpecifier};
