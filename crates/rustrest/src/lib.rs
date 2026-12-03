//! rustrest: fondasi REST API (Axum + PostgreSQL + sqlx) untuk proyek internal.

pub mod auth;
pub mod config;
pub mod ctx;
pub mod db;
pub mod error;
pub mod health;
pub mod http;
pub mod pagination;
pub mod rbac;
pub mod response;
pub mod server;
pub mod storage;
pub mod users;
pub mod validation;
pub mod welcome;

pub use ctx::Ctx;
pub use server::{Builtin, Server};

pub mod prelude {
    pub use crate::{
        Ctx,
        auth::AuthUser,
        error::{AppError, AppResult},
        http::{Json, Path, Query},
        pagination::PageQuery,
        rbac::guard,
        response,
        validation::ValidatedRequest,
    };
}
