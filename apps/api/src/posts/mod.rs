//! Domain posts: contoh fitur aplikasi di atas rustrest.

mod domain;
mod dto;
mod handler;
mod repo;
mod service;

use actix_web::{middleware::from_fn, web};
use rustrest::rbac::guard;

pub use service::PostService;

/// Scope `/posts` (dipasang di bawah `/api/v1`).
pub fn routes(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/posts")
            .route(
                "",
                web::get()
                    .to(handler::list)
                    .wrap(from_fn(guard::permission("posts.view"))),
            )
            .route(
                "",
                web::post()
                    .to(handler::create)
                    .wrap(from_fn(guard::permission("posts.create"))),
            )
            .route(
                "/{id}",
                web::get()
                    .to(handler::get)
                    .wrap(from_fn(guard::permission("posts.view"))),
            )
            // Update/delete: pemilik ATAU `posts.manage` (dicek di service).
            .route("/{id}", web::put().to(handler::update))
            .route("/{id}", web::delete().to(handler::delete)),
    );
}
