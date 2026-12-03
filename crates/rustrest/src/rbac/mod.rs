//! RBAC mengikuti pola spatie/laravel-permission.

pub mod domain;
pub mod dto;
pub mod guard;
pub mod handler;
pub mod repo;
pub mod service;

use axum::{
    Router,
    routing::{delete, get, put},
};

pub use repo::RbacRepository;
pub use service::RbacService;

/// `/roles` dan `/permissions` (perlu `roles.manage`).
/// Route akses per user ada di `users::routes` (`/users/{id}/...`).
pub fn routes() -> Router {
    Router::new()
        .route(
            "/roles",
            get(handler::list_roles).post(handler::create_role),
        )
        .route(
            "/roles/{id}",
            get(handler::get_role).delete(handler::delete_role),
        )
        .route(
            "/roles/{id}/permissions",
            put(handler::sync_role_permissions),
        )
        .route(
            "/permissions",
            get(handler::list_permissions).post(handler::create_permission),
        )
        .route("/permissions/{id}", delete(handler::delete_permission))
        .route_layer(guard::permission("roles.manage"))
}
