//! Storage file: local, S3 (dan yang kompatibel S3), in-memory untuk test.

pub mod config;
pub mod detect;
pub mod dto;
pub mod handler;
pub mod key;
pub mod policy;
pub mod repo;
pub mod service;
pub mod store;

pub use config::{StorageConfig, StorageDriver};
pub use dto::FileResponse;
pub use policy::UploadPolicy;
pub use repo::FileRecord;
pub use service::FileService;
pub use store::{Storage, Stored};

use actix_governor::Governor;
use actix_web::{middleware::from_fn, web};

use crate::{http::rate_limit::Limiter, rbac::guard};

/// Scope `/files` (di bawah `/api/v1`). Upload memakai rate limit tersendiri.
pub fn routes(cfg: &mut web::ServiceConfig, upload_limiter: &Limiter) {
    cfg.service(
        web::scope("/files")
            .service(
                web::resource("").route(web::get().to(handler::list)).route(
                    web::post()
                        .to(handler::upload)
                        .wrap(from_fn(guard::permission("files.upload")))
                        // Hanya upload yang memakai rate limit upload.
                        .wrap(Governor::new(upload_limiter)),
                ),
            )
            .route("/{id}", web::get().to(handler::show))
            .route("/{id}/download", web::get().to(handler::download))
            .route("/{id}", web::delete().to(handler::delete)),
    );
}

/// `/storage/public/...` untuk driver local (S3 menyajikan file publik dari bucket/CDN).
pub fn public_routes(cfg: &mut web::ServiceConfig) {
    cfg.route(
        "/storage/public/{yyyy}/{mm}/{name}",
        web::get().to(handler::serve_public),
    );
}

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    Private,
    Public,
}

impl Visibility {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Private => "private",
            Self::Public => "public",
        }
    }
}
