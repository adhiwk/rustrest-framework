use std::sync::Mutex;

use axum::{
    Extension,
    body::Body,
    extract::{Multipart, multipart::MultipartRejection},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use uuid::Uuid;

use super::{UploadPolicy, Visibility, detect};
use crate::{
    auth::AuthUser,
    ctx::Ctx,
    error::{AppError, AppResult},
    http::{Path, Query},
    pagination::PageQuery,
    response,
    validation::ValidatedRequest,
};

/// Permission untuk mengunggah file publik.
pub const PUBLISH: &str = "files.publish";

/// `POST /files` (multipart): field opsional `visibility` (`private`|`public`) lalu `file`.
pub async fn upload(
    Extension(ctx): Extension<Ctx>,
    actor: AuthUser,
    payload: Result<Multipart, MultipartRejection>,
) -> AppResult<Response> {
    let payload = payload.map_err(|e| AppError::BadRequest(e.body_text()))?;
    // Ditulis callback field teks, dibaca saat policy dipilih (future harus `Send`).
    let visibility = Mutex::new(Visibility::Private);
    let allowed = &ctx.config.upload_allowed;
    let record = ctx
        .files
        .store_multipart_with(
            payload,
            &actor,
            |name, value| {
                let v = match (name, value.as_str()) {
                    ("visibility", "private") => Visibility::Private,
                    ("visibility", "public") => Visibility::Public,
                    ("visibility", _) => {
                        return Err(AppError::BadRequest(
                            "visibility harus `private` atau `public`".into(),
                        ));
                    }
                    (other, _) => {
                        return Err(AppError::BadRequest(format!(
                            "Field tidak dikenal: {other}"
                        )));
                    }
                };
                *visibility.lock().expect("mutex") = v;
                Ok(())
            },
            |actor| {
                // Route bawaan mengikuti UPLOAD_MAX_BYTES sepenuhnya (bukan default policy 10 MiB).
                let policy = UploadPolicy::of(allowed).max_bytes(ctx.storage.max_bytes());
                match *visibility.lock().expect("mutex") {
                    Visibility::Private => Ok(policy),
                    Visibility::Public if actor.can(PUBLISH) => Ok(policy.public()),
                    Visibility::Public => Err(AppError::Forbidden(
                        "Butuh permission files.publish untuk file publik".into(),
                    )),
                }
            },
        )
        .await?;
    Ok(response::success(
        StatusCode::CREATED,
        "File diunggah",
        ctx.files.to_response(record),
    ))
}

#[derive(Deserialize)]
pub struct FileFilter {
    pub owner_id: Option<Uuid>,
}

/// `GET /files?page=&per_page=&owner_id=`: file sendiri; `files.manage` melihat semua.
pub async fn list(
    Extension(ctx): Extension<Ctx>,
    actor: AuthUser,
    Query(page): Query<PageQuery>,
    Query(filter): Query<FileFilter>,
) -> AppResult<Response> {
    let page = page.into_valid()?;
    let (files, total) = ctx.files.list(&actor, filter.owner_id, &page).await?;
    let data: Vec<_> = files
        .into_iter()
        .map(|f| ctx.files.to_response(f))
        .collect();
    Ok(response::paginated("OK", data, page.meta(total)))
}

pub async fn show(
    Extension(ctx): Extension<Ctx>,
    actor: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Response> {
    let file = ctx.files.get(id, &actor).await?;
    Ok(response::ok("OK", ctx.files.to_response(file)))
}

pub async fn download(
    Extension(ctx): Extension<Ctx>,
    actor: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Response> {
    ctx.files.download(id, &actor).await
}

pub async fn delete(
    Extension(ctx): Extension<Ctx>,
    actor: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Response> {
    ctx.files.delete(id, &actor).await?;
    Ok(response::no_content())
}

/// `GET /storage/public/{yyyy}/{mm}/{name}` (driver local): tanpa token, tanpa query DB.
/// Path divalidasi ketat sehingga hanya key `public/` buatan server yang bisa dibaca.
pub async fn serve_public(
    Extension(ctx): Extension<Ctx>,
    Path((yyyy, mm, name)): Path<(String, String, String)>,
) -> AppResult<Response> {
    let not_found = || AppError::NotFound("File tidak ditemukan".into());
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(&yyyy, 4) || !digits(&mm, 2) {
        return Err(not_found());
    }
    let (stem, ext) = name.rsplit_once('.').ok_or_else(not_found)?;
    let canonical = Uuid::parse_str(stem).is_ok_and(|u| u.to_string() == stem);
    let mime = detect::mime_for_ext(ext)
        .filter(|_| canonical)
        .ok_or_else(not_found)?;

    let (body, size) = ctx
        .storage
        .open(&format!("public/{yyyy}/{mm}/{name}"))
        .await?;
    Ok((
        [
            (header::CONTENT_TYPE, mime.to_string()),
            (header::CONTENT_LENGTH, size.to_string()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".into()),
            (header::CONTENT_DISPOSITION, "inline".into()),
            // Nama berbasis uuid tidak pernah berganti isi.
            (
                header::CACHE_CONTROL,
                "public, max-age=31536000, immutable".into(),
            ),
        ],
        Body::from_stream(body),
    )
        .into_response())
}
