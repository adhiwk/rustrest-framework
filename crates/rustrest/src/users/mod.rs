//! User: entitas, repository, listing.

pub mod dto;
pub mod handler;
pub mod repo;
pub mod service;

use axum::{
    Router,
    handler::Handler,
    routing::{get, put},
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

pub use repo::UserRepository;
pub use service::UserService;

use crate::rbac::{self, guard};

#[derive(Debug, Clone)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub password_hash: String,
    /// Harus sama dengan klaim `ver` JWT; dinaikkan untuk mencabut token lama.
    pub token_version: i32,
    /// Terisi bila akun dinonaktifkan admin: login dan token ditolak.
    pub disabled_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct UserResponse {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub disabled_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<User> for UserResponse {
    fn from(u: User) -> Self {
        Self {
            id: u.id,
            email: u.email,
            name: u.name,
            disabled_at: u.disabled_at,
            created_at: u.created_at,
            updated_at: u.updated_at,
        }
    }
}

/// Route `/users`: listing (`users.view`), pengelolaan akun (`users.manage`), dan
/// pengelolaan akses per user (RBAC).
pub fn routes() -> Router {
    let manage = || guard::permission("users.manage");
    let roles = || guard::permission("roles.manage");
    Router::new()
        .route(
            "/users",
            get(handler::list.layer(guard::permission("users.view")))
                .post(handler::create.layer(manage())),
        )
        .route(
            "/users/{id}/password",
            put(handler::reset_password.layer(manage())),
        )
        .route(
            "/users/{id}/status",
            put(handler::set_status.layer(manage())),
        )
        .route(
            "/users/{id}/access",
            get(rbac::handler::user_access.layer(guard::permission("users.view|roles.manage"))),
        )
        .route(
            "/users/{id}/roles",
            put(rbac::handler::sync_user_roles.layer(roles())),
        )
        .route(
            "/users/{id}/permissions",
            put(rbac::handler::sync_user_permissions.layer(roles())),
        )
}
