use std::sync::Arc;

use crate::{EmailError, EmailMessage, EmailProvider, EmailSender, EmailTemplateRenderer};

pub struct EmailSenderService {
    renderer: Arc<dyn EmailTemplateRenderer>,
    provider: Arc<dyn EmailProvider>,
}

impl EmailSenderService {
    #[must_use]
    pub fn new(renderer: Arc<dyn EmailTemplateRenderer>, provider: Arc<dyn EmailProvider>) -> Self {
        Self { renderer, provider }
    }
}

#[async_trait::async_trait]
impl EmailSender for EmailSenderService {
    async fn send(&self, message: EmailMessage) -> Result<(), EmailError> {
        let rendered = self.renderer.render(&message).await?;
        self.provider.send(&rendered).await
    }
}
