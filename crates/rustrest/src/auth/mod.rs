//! Autentikasi: registrasi, login (JWT + Argon2), extractor `AuthUser`.

pub mod dto;
pub mod extractor;
pub mod handler;
pub mod service;

use axum::{
    Router,
    handler::Handler,
    middleware::from_fn_with_state,
    routing::{get, post, put},
};

pub use extractor::AuthUser;
pub use service::{AuthService, Claims};

use crate::http::rate_limit::{self, Limiter};

/// `/auth/login`, `/auth/register` (bila `registration`), `/auth/password` (rate limit
/// ketat: semuanya menebak password), `/auth/me`, `/auth/logout`.
pub fn routes(auth_limiter: &Limiter, registration: bool) -> Router {
    let limited = || from_fn_with_state(auth_limiter.clone(), rate_limit::enforce);
    let mut router = Router::new()
        .route("/auth/login", post(handler::login.layer(limited())))
        .route(
            "/auth/password",
            put(handler::change_password.layer(limited())),
        )
        .route("/auth/me", get(handler::me))
        .route("/auth/logout", post(handler::logout));
    if registration {
        router = router.route("/auth/register", post(handler::register.layer(limited())));
    }
    router
}
