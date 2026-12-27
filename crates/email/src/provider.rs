use laks_common::email_address::EmailAddress;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor, message::Mailbox};
use serde::Serialize;
use std::time::Duration;

use crate::{EmailError, EmailProvider, RenderedEmail};

#[derive(Clone)]
pub struct SmtpEmailProvider {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
}

impl SmtpEmailProvider {
    #[must_use]
    pub fn new(transport: AsyncSmtpTransport<Tokio1Executor>, from: Mailbox) -> Self {
        Self { transport, from }
    }
}

#[async_trait::async_trait]
impl EmailProvider for SmtpEmailProvider {
    async fn send(&self, email: &RenderedEmail) -> Result<(), EmailError> {
        let message = Message::builder()
            .from(self.from.clone())
            .to(email
                .to
                .as_str()
                .parse()
                .map_err(|_| EmailError::Permanent)?)
            .subject(&email.subject)
            .multipart(lettre::message::MultiPart::alternative_plain_html(
                email.text.clone(),
                email.html.clone(),
            ))
            .map_err(|_| EmailError::Permanent)?;
        match self.transport.send(message).await {
            Ok(_) => Ok(()),
            Err(error) => {
                let text = error.to_string();
                if text.contains("421")
                    || text.contains("450")
                    || text.contains("451")
                    || text.contains("452")
                {
                    Err(EmailError::Temporary)
                } else {
                    Err(EmailError::Permanent)
                }
            }
        }
    }
}

#[derive(Clone)]
pub struct ResendEmailProvider {
    client: reqwest::Client,
    api_key: String,
    from: EmailAddress,
}

impl ResendEmailProvider {
    #[must_use]
    pub fn new(api_key: String, from: EmailAddress) -> Self {
        Self {
            client: reqwest::Client::new(),
            api_key,
            from,
        }
    }
}

#[derive(Serialize)]
struct ResendPayload<'a> {
    from: &'a str,
    to: [&'a str; 1],
    subject: &'a str,
    html: &'a str,
    text: &'a str,
}

#[async_trait::async_trait]
impl EmailProvider for ResendEmailProvider {
    async fn send(&self, email: &RenderedEmail) -> Result<(), EmailError> {
        let payload = ResendPayload {
            from: self.from.as_str(),
            to: [email.to.as_str()],
            subject: &email.subject,
            html: &email.html,
            text: &email.text,
        };
        let response = self
            .client
            .post("https://api.resend.com/emails")
            .timeout(Duration::from_secs(30))
            .bearer_auth(&self.api_key)
            .json(&payload)
            .send()
            .await
            .map_err(|_| EmailError::Temporary)?;
        if response.status().is_success() {
            Ok(())
        } else if response.status().is_server_error()
            || response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS
        {
            Err(EmailError::Temporary)
        } else {
            Err(EmailError::Permanent)
        }
    }
}
