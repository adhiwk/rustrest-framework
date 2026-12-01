//! RBAC mengikuti pola spatie/laravel-permission.

pub mod domain;
pub mod dto;
pub mod guard;
pub mod handler;
pub mod repo;
pub mod service;

use actix_web::{middleware::from_fn, web};

pub use repo::RbacRepository;
pub use service::RbacService;

/// `/roles` dan `/permissions` (perlu `roles.manage`).
/// Route akses per user ada di `users::routes` (`/users/{id}/...`).
pub fn routes(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/roles")
            .wrap(from_fn(guard::permission("roles.manage")))
            .route("", web::get().to(handler::list_roles))
            .route("", web::post().to(handler::create_role))
            .route("/{id}", web::get().to(handler::get_role))
            .route("/{id}", web::delete().to(handler::delete_role))
            .route(
                "/{id}/permissions",
                web::put().to(handler::sync_role_permissions),
            ),
    )
    .service(
        web::scope("/permissions")
            .wrap(from_fn(guard::permission("roles.manage")))
            .route("", web::get().to(handler::list_permissions))
            .route("", web::post().to(handler::create_permission))
            .route("/{id}", web::delete().to(handler::delete_permission)),
    );
}
