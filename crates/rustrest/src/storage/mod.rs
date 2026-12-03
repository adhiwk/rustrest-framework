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

use axum::{
    Router, extract::DefaultBodyLimit, handler::Handler, middleware::from_fn_with_state,
    routing::get,
};

use crate::{
    http::rate_limit::{self, Limiter},
    rbac::guard,
};

/// Ruang untuk header multipart & field teks di atas ukuran file.
const MULTIPART_OVERHEAD: u64 = 64 * 1024;

/// Route `/files` (di bawah `/api/v1`). Upload memakai rate limit tersendiri dan
/// batas body `UPLOAD_MAX_BYTES` (route lain dibatasi 64 KiB).
pub fn routes(upload_limiter: &Limiter, upload_max_bytes: u64) -> Router {
    let body_limit =
        usize::try_from(upload_max_bytes.saturating_add(MULTIPART_OVERHEAD)).unwrap_or(usize::MAX);
    let upload = handler::upload
        .layer(guard::permission("files.upload"))
        // Hanya upload yang memakai rate limit upload.
        .layer(from_fn_with_state(
            upload_limiter.clone(),
            rate_limit::enforce,
        ))
        .layer(DefaultBodyLimit::max(body_limit));
    Router::new()
        .route("/files", get(handler::list).post(upload))
        .route("/files/{id}", get(handler::show).delete(handler::delete))
        .route("/files/{id}/download", get(handler::download))
}

/// `/storage/public/...` untuk driver local (S3 menyajikan file publik dari bucket/CDN).
pub fn public_routes() -> Router {
    Router::new().route(
        "/storage/public/{yyyy}/{mm}/{name}",
        get(handler::serve_public),
    )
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
