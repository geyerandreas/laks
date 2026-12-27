pub mod outbox;
pub mod provider;
pub mod renderer;
pub mod sender;
pub mod worker;

use std::fmt::{Display, Formatter};

use laks_common::email_address::EmailAddress;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Locale(String);

impl Locale {
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Display for Locale {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Default for Locale {
    fn default() -> Self {
        Self::new("en")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum EmailTemplate {
    Welcome {
        user_name: String,
    },
    EmailVerification {
        verification_url: String,
    },
    PasswordReset {
        reset_url: String,
    },
    EmailChangeConfirmation {
        confirmation_url: String,
    },
    EmailChangeNotification,
    OrganizationInvitation {
        organization_name: String,
        invitation_url: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmailMessage {
    pub to: EmailAddress,
    pub locale: Locale,
    pub template: EmailTemplate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedEmail {
    pub to: EmailAddress,
    pub subject: String,
    pub html: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EmailError {
    #[error("email rendering failed")]
    Render,
    #[error("email serialization failed")]
    Serialization,
    #[error("email provider is temporarily unavailable")]
    Temporary,
    #[error("email provider rejected the message permanently")]
    Permanent,
    #[error("email outbox database operation failed")]
    Database,
}

impl EmailError {
    #[must_use]
    pub const fn is_temporary(&self) -> bool {
        matches!(self, Self::Temporary)
    }
}

#[async_trait::async_trait]
pub trait EmailTemplateRenderer: Send + Sync {
    async fn render(&self, message: &EmailMessage) -> Result<RenderedEmail, EmailError>;
}

#[async_trait::async_trait]
pub trait EmailProvider: Send + Sync {
    async fn send(&self, email: &RenderedEmail) -> Result<(), EmailError>;
}

#[async_trait::async_trait]
pub trait EmailSender: Send + Sync {
    async fn send(&self, message: EmailMessage) -> Result<(), EmailError>;
}
