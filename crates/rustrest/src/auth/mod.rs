//! Autentikasi: registrasi, login (JWT + Argon2), extractor `AuthUser`.

pub mod dto;
pub mod extractor;
pub mod handler;
pub mod service;

use actix_governor::Governor;
use actix_web::web;

pub use extractor::AuthUser;
pub use service::{AuthService, Claims};

use crate::http::rate_limit::Limiter;

/// `/auth/register`, `/auth/login` (rate limit ketat), `/auth/me`.
pub fn routes(cfg: &mut web::ServiceConfig, auth_limiter: &Limiter) {
    cfg.service(
        web::resource("/auth/register")
            .wrap(Governor::new(auth_limiter))
            .route(web::post().to(handler::register)),
    )
    .service(
        web::resource("/auth/login")
            .wrap(Governor::new(auth_limiter))
            .route(web::post().to(handler::login)),
    )
    .route("/auth/me", web::get().to(handler::me));
}
