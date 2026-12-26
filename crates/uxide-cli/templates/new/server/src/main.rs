//! The server: `cargo run`.

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::header::{ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN, CONTENT_TYPE};
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::IntoResponse;
use uxide::{Request, Response, Service};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = Router::new().fallback(answer).with_state({{lib}}::server::service());
    // Behind something that speaks HTTPS, for more than your own network.
    let address = std::env::var("ADDRESS").unwrap_or("127.0.0.1:8080".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("Listening on http://{address}");
    axum::serve(listener, app).await
}

/// Hands every request to the `Service`, which knows no web framework.
async fn answer(State(service): State<Service>, method: Method, uri: Uri, headers: HeaderMap, body: Bytes) -> impl IntoResponse {
    // A browser asks first whether a page of another address may do this.
    let response = if method == Method::OPTIONS {
        Response::new(204)
    } else {
        let mut request = Request::new(method.as_str(), uri.to_string());
        for (name, value) in &headers {
            request = request.header(name.as_str(), value.to_str().unwrap_or_default());
        }
        request.body = Some(body.to_vec());
        service.answer(request).await
    };
    let status = StatusCode::from_u16(response.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    // Any page may ask. Name your own instead once people sign in with cookies.
    let headers = [
        (CONTENT_TYPE, "application/json"),
        (ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
        (ACCESS_CONTROL_ALLOW_METHODS, "*"),
        (ACCESS_CONTROL_ALLOW_HEADERS, "*"),
    ];
    (status, headers, response.body)
}
