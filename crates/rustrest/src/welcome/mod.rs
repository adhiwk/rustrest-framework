//! Halaman sambutan di `GET /`: perkenalan rustrest untuk tim.
//! Aset ter-embed di binary; CSP ketat tanpa `unsafe-inline`.

use axum::{
    Router,
    http::header,
    response::{IntoResponse, Response},
    routing::get,
};

const INDEX: &str = include_str!("index.html");
const CSS: &str = include_str!("welcome.css");
const JS: &str = include_str!("welcome.js");

/// Mengizinkan aset sendiri + Google Fonts; script inline tetap diblokir.
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' https://fonts.googleapis.com; \
font-src https://fonts.gstatic.com; img-src 'self' data:; connect-src 'none'; \
base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

pub fn routes() -> Router {
    Router::new()
        .route("/", get(index))
        .route("/_rustrest/welcome.css", get(css))
        .route("/_rustrest/welcome.js", get(js))
}

async fn index() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CONTENT_SECURITY_POLICY, CSP),
        ],
        INDEX,
    )
        .into_response()
}

async fn css() -> Response {
    asset("text/css; charset=utf-8", CSS)
}

async fn js() -> Response {
    asset("text/javascript; charset=utf-8", JS)
}

fn asset(content_type: &'static str, body: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, content_type),
            // Ikut berubah setiap rilis binary; cache singkat cukup.
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        body,
    )
        .into_response()
}
