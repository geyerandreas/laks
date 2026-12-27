use crate::{
    EmailError, EmailMessage, EmailTemplate, EmailTemplateRenderer, Locale, RenderedEmail,
};

#[derive(Default)]
pub struct SimpleTemplateRenderer;

impl SimpleTemplateRenderer {
    fn copy(template: &EmailTemplate, locale: &Locale) -> (String, String, String) {
        let _ = locale;
        match template {
            EmailTemplate::Welcome { user_name } => (
                "Welcome to Laks".to_owned(),
                format!(
                    "<html><body><h1>Welcome, {user_name}</h1><p>Welcome to Laks.</p></body></html>"
                ),
                format!("Welcome, {user_name}\n\nWelcome to Laks."),
            ),
            EmailTemplate::EmailVerification { verification_url } => (
                "Verify your Laks email address".to_owned(),
                format!(
                    "<html><body><p>Verify your email address:</p><p><a href=\"{verification_url}\">Verify email</a></p></body></html>"
                ),
                format!("Verify your email address:\n\n{verification_url}"),
            ),
            EmailTemplate::PasswordReset { reset_url } => (
                "Reset your Laks password".to_owned(),
                format!(
                    "<html><body><p>Reset your password:</p><p><a href=\"{reset_url}\">Reset password</a></p></body></html>"
                ),
                format!("Reset your password:\n\n{reset_url}"),
            ),
            EmailTemplate::EmailChangeConfirmation { confirmation_url } => (
                "Confirm your Laks email change".to_owned(),
                format!(
                    "<html><body><p>Confirm your email change:</p><p><a href=\"{confirmation_url}\">Confirm</a></p></body></html>"
                ),
                format!("Confirm your email change:\n\n{confirmation_url}"),
            ),
            EmailTemplate::EmailChangeNotification => (
                "Your Laks email address changed".to_owned(),
                "<html><body><p>Your Laks email address changed.</p></body></html>".to_owned(),
                "Your Laks email address changed.".to_owned(),
            ),
            EmailTemplate::OrganizationInvitation {
                organization_name,
                invitation_url,
            } => (
                format!("Invitation to {organization_name}"),
                format!(
                    "<html><body><p>You have been invited to {organization_name}:</p><p><a href=\"{invitation_url}\">Accept invitation</a></p></body></html>"
                ),
                format!("You have been invited to {organization_name}:\n\n{invitation_url}"),
            ),
        }
    }
}

#[async_trait::async_trait]
impl EmailTemplateRenderer for SimpleTemplateRenderer {
    async fn render(&self, message: &EmailMessage) -> Result<RenderedEmail, EmailError> {
        let (subject, html, text) = Self::copy(&message.template, &message.locale);
        Ok(RenderedEmail {
            to: message.to.clone(),
            subject,
            html,
            text,
        })
    }
}

#[cfg(test)]
mod tests {
    use laks_common::email_address::EmailAddress;

    use super::*;

    #[tokio::test]
    async fn verification_template_contains_text_and_html() {
        let message = EmailMessage {
            to: EmailAddress::new_unchecked("person@example.com"),
            locale: Locale::default(),
            template: EmailTemplate::EmailVerification {
                verification_url: "https://example.com/verify?token=secret".to_owned(),
            },
        };
        let rendered = SimpleTemplateRenderer
            .render(&message)
            .await
            .expect("template should render");
        assert!(rendered.html.contains("https://example.com/verify"));
        assert!(rendered.text.contains("https://example.com/verify"));
    }
}
