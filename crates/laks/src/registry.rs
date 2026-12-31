use axum::{
    extract::FromRequestParts,
    http::{StatusCode, header::ACCEPT},
};
use std::future::Future;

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

    fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        let result = parts
            .headers
            .get(ACCEPT)
            .and_then(|value| value.to_str().ok())
            .map_or(Ok(Self::Html), |accept| {
                let mut selected = (0.0_f32, Self::Html);
                for item in accept.split(',') {
                    let mut parts = item.trim().split(';');
                    let media_type = parts.next().unwrap_or("").trim();
                    let quality = parts
                        .filter_map(|parameter| parameter.trim().strip_prefix("q="))
                        .find_map(|value| value.parse::<f32>().ok())
                        .unwrap_or(1.0);
                    if !(0.0..=1.0).contains(&quality) || quality <= selected.0 {
                        continue;
                    }
                    selected = match media_type {
                        SIMPLE_JSON_MIME => (quality, Self::Json),
                        LAKS_JSON_MIME => (quality, Self::LaksJson),
                        "text/html" => (quality, Self::Html),
                        _ => continue,
                    };
                }
                Ok(if selected.0 > 0.0 {
                    selected.1
                } else {
                    Self::Html
                })
            });
        std::future::ready(result)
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
        let (mut parts, ()) = request.into_parts();

        let format = ResponseFormat::from_request_parts(&mut parts, &()).await;

        assert!(matches!(format, Ok(ResponseFormat::LaksJson)));
    }
}
