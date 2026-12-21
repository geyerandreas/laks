use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(info(
    title = "laks API",
    version = "0.1.1",
    description = "Self-hosted Python registry. PEP 503/691 package endpoints are available at /api/v1/registry/, Twine uploads at /api/v1/registry/legacy/, and Warehouse-compatible metadata at /api/v1/registry/{project}/json and /api/v1/registry/{project}/{version}/json. Management endpoints are grouped under /api/v1/."
))]
pub struct ApiDoc;
