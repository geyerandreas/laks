use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(info(
    title = "laks API",
    version = "0.1.1",
    description = "Self-hosted Python registry. Public package clients use the PEP 503/691 endpoints at /simple/, Twine uploads at /legacy/, and Warehouse-compatible metadata at /pypi/. Management endpoints are grouped under /api/v1/."
))]
pub struct ApiDoc;
