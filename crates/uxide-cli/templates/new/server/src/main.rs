//! The server: `cargo run`.

use axum::Router;
use axum::body::to_bytes;
use axum::extract::{Request as Asked, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use uxide::{Refusal, Request, Response, Service};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    // Any page may ask. Name your own instead: https://app.example.com
    let service = {{lib}}::server::service().allow_origin("*");
    let app = Router::new().fallback(answer).with_state(service);
    // Behind something that speaks HTTPS, for more than your own network.
    let address = std::env::var("ADDRESS").unwrap_or("127.0.0.1:8080".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("Listening on http://{address}");
    axum::serve(listener, app).await
}

/// Hands every request to the `Service`, which knows no web framework.
async fn answer(State(service): State<Service>, asked: Asked) -> impl IntoResponse {
    let (parts, body) = asked.into_parts();
    let mut request = Request::new(parts.method.as_str(), parts.uri.to_string());
    for (name, value) in &parts.headers {
        request = request.header(name.as_str(), value.to_str().unwrap_or_default());
    }
    let limit = service.body_limit(&request.method, &request.url);
    let response = match to_bytes(body, limit).await {
        Ok(body) => {
            request.body = Some(body.to_vec());
            service.answer(request).await
        }
        Err(_) => Response::from(Refusal::new(413, "This is too large")),
    };
    let status = StatusCode::from_u16(response.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let mut headers = HeaderMap::new();
    for (name, value) in &response.headers {
        if let (Ok(name), Ok(value)) = (name.parse::<HeaderName>(), HeaderValue::from_str(value)) {
            headers.append(name, value);
        }
    }
    (status, headers, response.body)
}
