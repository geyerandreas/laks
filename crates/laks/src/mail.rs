use laks_appstate::Mailer;

const VERIFY_EMAIL_HTML: &str = include_str!("../templates/verify-email.html");
const RESET_PASSWORD_HTML: &str = include_str!("../templates/reset-password.html");

const NAME: &str = "__LAKS_NAME__";
const ACTION_URL: &str = "__LAKS_ACTION_URL__";

pub enum Template {
    VerifyEmail,
    ResetPassword,
}

impl Template {
    /// Renders and sends a template with the given recipient-specific values.
    ///
    /// # Errors
    ///
    /// Returns an error if the message cannot be built or SMTP delivery fails.
    pub async fn send(
        self,
        mailer: &Mailer,
        recipient: &str,
        name: &str,
        action_url: &str,
    ) -> anyhow::Result<()> {
        validate_action_url(action_url)?;
        let (subject, html) = self.sources();
        let rendered_html = render_html(html, name, action_url);

        mailer.send(recipient, subject, &rendered_html).await
    }

    const fn sources(&self) -> (&'static str, &'static str) {
        match self {
            Self::VerifyEmail => ("Verify your email", VERIFY_EMAIL_HTML),
            Self::ResetPassword => ("Reset your password", RESET_PASSWORD_HTML),
        }
    }
}

fn validate_action_url(action_url: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        action_url.starts_with("https://") || action_url.starts_with("http://"),
        "email action URL must use HTTP or HTTPS"
    );
    Ok(())
}

fn render_html(template: &str, name: &str, action_url: &str) -> String {
    template
        .replace(NAME, &escape_html(name))
        .replace(ACTION_URL, &escape_html(action_url))
}

fn escape_html(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(character),
        }
    }
    escaped
}
