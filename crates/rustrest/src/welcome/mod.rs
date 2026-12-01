//! Halaman sambutan di `GET /`: perkenalan rustrest untuk tim.
//! Aset ter-embed di binary; CSP ketat tanpa `unsafe-inline`.

use actix_web::{HttpResponse, http::header, web};

const INDEX: &str = include_str!("index.html");
const CSS: &str = include_str!("welcome.css");
const JS: &str = include_str!("welcome.js");

/// Mengizinkan aset sendiri + Google Fonts; script inline tetap diblokir.
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' https://fonts.googleapis.com; \
font-src https://fonts.gstatic.com; img-src 'self' data:; connect-src 'none'; \
base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

pub fn routes(cfg: &mut web::ServiceConfig) {
    cfg.route("/", web::get().to(index))
        .route("/_rustrest/welcome.css", web::get().to(css))
        .route("/_rustrest/welcome.js", web::get().to(js));
}

async fn index() -> HttpResponse {
    HttpResponse::Ok()
        .content_type("text/html; charset=utf-8")
        .insert_header((header::CONTENT_SECURITY_POLICY, CSP))
        .body(INDEX)
}

async fn css() -> HttpResponse {
    asset("text/css; charset=utf-8", CSS)
}

async fn js() -> HttpResponse {
    asset("text/javascript; charset=utf-8", JS)
}

fn asset(content_type: &'static str, body: &'static str) -> HttpResponse {
    HttpResponse::Ok()
        .content_type(content_type)
        // Ikut berubah setiap rilis binary; cache singkat cukup.
        .insert_header((header::CACHE_CONTROL, "public, max-age=3600"))
        .body(body)
}
