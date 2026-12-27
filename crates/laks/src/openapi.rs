use utoipa::{
    Modify, OpenApi,
    openapi::security::{ApiKey, ApiKeyValue, SecurityScheme},
};

#[derive(OpenApi)]
#[openapi(
    info(
        title = "laks API",
        version = "0.1.2",
        description = "Self-hosted Python registry. PEP 503/691 package endpoints are available at /api/v1/registry/, Twine uploads at /api/v1/registry/legacy/, and Warehouse-compatible metadata at /api/v1/registry/{project}/json and /api/v1/registry/{project}/{version}/json. Management endpoints are grouped under /api/v1/."
    ),
    modifiers(&SecurityAddon),
)]
pub struct ApiDoc;

pub(crate) struct SecurityAddon;

impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);

        components.add_security_scheme(
            "session_cookie",
            // Must match `AUTH_COOKIE_NAME` in `routes/identity.rs` (private
            // to that module, so the literal is duplicated here).
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new("auth_token"))),
        );
    }
}
