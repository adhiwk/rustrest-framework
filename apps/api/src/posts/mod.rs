//! Domain posts: contoh fitur aplikasi di atas rustrest.

mod domain;
mod dto;
mod handler;
mod repo;
mod service;

use axum::{Router, handler::Handler, routing::get};
use rustrest::rbac::guard;

pub use service::PostService;

/// Route `/posts` (dipasang di bawah `/api/v1`).
pub fn routes() -> Router {
    let view = || guard::permission("posts.view");
    Router::new()
        .route(
            "/posts",
            get(handler::list.layer(view()))
                .post(handler::create.layer(guard::permission("posts.create"))),
        )
        .route(
            "/posts/{id}",
            get(handler::get.layer(view()))
                // Update/delete: pemilik ATAU `posts.manage` (dicek di service).
                .put(handler::update)
                .delete(handler::delete),
        )
}
