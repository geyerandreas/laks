use axum::{
    extract::FromRequestParts,
    http::{StatusCode, header::ACCEPT},
};

pub const LAKS_JSON_MIME: &str = "application/vnd.laks.v1+json";
pub const SIMPLE_JSON_MIME: &str = "application/vnd.pypi.simple.v1+json";

pub enum ResponseFormat {
    Html,
    Json,
    LaksJson,
}

impl<S> FromRequestParts<S> for ResponseFormat
where
    S: Send + Sync,
{
    type Rejection = StatusCode;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _: &S,
    ) -> Result<Self, Self::Rejection> {
        if let Some(accept) = parts.headers.get(ACCEPT).and_then(|v| v.to_str().ok()) {
            if accept.contains(SIMPLE_JSON_MIME) {
                return Ok(ResponseFormat::Json);
            }
            if accept.contains(LAKS_JSON_MIME) {
                return Ok(ResponseFormat::LaksJson);
            }
        }
        Ok(ResponseFormat::Html)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        extract::FromRequestParts,
        http::{HeaderValue, Request, header::ACCEPT},
    };

    #[tokio::test]
    async fn selects_laks_json_for_simple_v1_accept_header() {
        let mut request = Request::new(());
        request
            .headers_mut()
            .insert(ACCEPT, HeaderValue::from_static(LAKS_JSON_MIME));
        let (mut parts, _) = request.into_parts();

        let format = ResponseFormat::from_request_parts(&mut parts, &()).await;

        assert!(matches!(format, Ok(ResponseFormat::LaksJson)));
    }
}
