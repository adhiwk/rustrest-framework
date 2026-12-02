//! User: entitas, repository, listing.

pub mod dto;
pub mod handler;
pub mod repo;
pub mod service;

use actix_web::{middleware::from_fn, web};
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

/// Scope `/users`: listing (`users.view`), pengelolaan akun (`users.manage`), dan
/// pengelolaan akses per user (RBAC).
pub fn routes(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/users")
            .route(
                "",
                web::get()
                    .to(handler::list)
                    .wrap(from_fn(guard::permission("users.view"))),
            )
            .route(
                "",
                web::post()
                    .to(handler::create)
                    .wrap(from_fn(guard::permission("users.manage"))),
            )
            .route(
                "/{id}/password",
                web::put()
                    .to(handler::reset_password)
                    .wrap(from_fn(guard::permission("users.manage"))),
            )
            .route(
                "/{id}/status",
                web::put()
                    .to(handler::set_status)
                    .wrap(from_fn(guard::permission("users.manage"))),
            )
            .route(
                "/{id}/access",
                web::get()
                    .to(rbac::handler::user_access)
                    .wrap(from_fn(guard::permission("users.view|roles.manage"))),
            )
            .route(
                "/{id}/roles",
                web::put()
                    .to(rbac::handler::sync_user_roles)
                    .wrap(from_fn(guard::permission("roles.manage"))),
            )
            .route(
                "/{id}/permissions",
                web::put()
                    .to(rbac::handler::sync_user_permissions)
                    .wrap(from_fn(guard::permission("roles.manage"))),
            ),
    );
}
