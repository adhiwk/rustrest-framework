//! Request ID: dibuat server untuk setiap request (UUID v7, urut waktu), dipasang
//! sebagai span tracing (sehingga ikut di setiap log, termasuk error internal) dan
//! dikirim ke klien lewat header `X-Request-Id` untuk pelaporan error.
//!
//! Header `X-Request-Id` dari klien sengaja diabaikan agar log tidak bisa dipalsukan.

use axum::{
    extract::Request,
    http::{HeaderName, HeaderValue},
    middleware::Next,
    response::Response,
};
use tracing::Instrument;
use uuid::Uuid;

pub const HEADER: HeaderName = HeaderName::from_static("x-request-id");

pub async fn request_id(req: Request, next: Next) -> Response {
    let id = Uuid::now_v7().to_string();
    let span = tracing::info_span!(
        "request",
        method = %req.method(),
        path = %req.uri().path(),
        request_id = %id,
    );
    let mut res = next.run(req).instrument(span).await;
    if let Ok(value) = HeaderValue::from_str(&id) {
        res.headers_mut().insert(HEADER, value);
    }
    res
}
