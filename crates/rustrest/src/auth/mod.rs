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

/// `/auth/login`, `/auth/register` (bila `registration`), `/auth/password` (rate limit
/// ketat: semuanya menebak password), `/auth/me`, `/auth/logout`.
pub fn routes(cfg: &mut web::ServiceConfig, auth_limiter: &Limiter, registration: bool) {
    if registration {
        cfg.service(
            web::resource("/auth/register")
                .wrap(Governor::new(auth_limiter))
                .route(web::post().to(handler::register)),
        );
    }
    cfg.service(
        web::resource("/auth/login")
            .wrap(Governor::new(auth_limiter))
            .route(web::post().to(handler::login)),
    )
    .service(
        web::resource("/auth/password")
            .wrap(Governor::new(auth_limiter))
            .route(web::put().to(handler::change_password)),
    )
    .route("/auth/me", web::get().to(handler::me))
    .route("/auth/logout", web::post().to(handler::logout));
}
