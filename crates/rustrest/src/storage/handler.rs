use std::cell::Cell;

use actix_multipart::Multipart;
use actix_web::{HttpResponse, http::StatusCode, web};
use serde::Deserialize;
use uuid::Uuid;

use super::{UploadPolicy, Visibility, detect};
use crate::{
    auth::AuthUser,
    ctx::Ctx,
    error::{AppError, AppResult},
    pagination::PageQuery,
    response,
    validation::ValidatedRequest,
};

/// Permission untuk mengunggah file publik.
pub const PUBLISH: &str = "files.publish";

/// `POST /files` (multipart): field opsional `visibility` (`private`|`public`) lalu `file`.
pub async fn upload(
    ctx: web::Data<Ctx>,
    actor: AuthUser,
    payload: Multipart,
) -> AppResult<HttpResponse> {
    let visibility = Cell::new(Visibility::Private);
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
                visibility.set(v);
                Ok(())
            },
            |actor| {
                // Route bawaan mengikuti UPLOAD_MAX_BYTES sepenuhnya (bukan default policy 10 MiB).
                let policy = UploadPolicy::of(allowed).max_bytes(ctx.storage.max_bytes());
                match visibility.get() {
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
    ctx: web::Data<Ctx>,
    actor: AuthUser,
    page: web::Query<PageQuery>,
    filter: web::Query<FileFilter>,
) -> AppResult<HttpResponse> {
    let page = page.into_inner().into_valid()?;
    let (files, total) = ctx.files.list(&actor, filter.owner_id, &page).await?;
    let data: Vec<_> = files
        .into_iter()
        .map(|f| ctx.files.to_response(f))
        .collect();
    Ok(response::paginated("OK", data, page.meta(total)))
}

pub async fn show(
    ctx: web::Data<Ctx>,
    actor: AuthUser,
    id: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let file = ctx.files.get(id.into_inner(), &actor).await?;
    Ok(response::ok("OK", ctx.files.to_response(file)))
}

pub async fn download(
    ctx: web::Data<Ctx>,
    actor: AuthUser,
    id: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    ctx.files.download(id.into_inner(), &actor).await
}

pub async fn delete(
    ctx: web::Data<Ctx>,
    actor: AuthUser,
    id: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    ctx.files.delete(id.into_inner(), &actor).await?;
    Ok(HttpResponse::NoContent().finish())
}

/// `GET /storage/public/{yyyy}/{mm}/{name}` (driver local): tanpa token, tanpa query DB.
/// Path divalidasi ketat sehingga hanya key `public/` buatan server yang bisa dibaca.
pub async fn serve_public(
    ctx: web::Data<Ctx>,
    path: web::Path<(String, String, String)>,
) -> AppResult<HttpResponse> {
    let (yyyy, mm, name) = path.into_inner();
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
    Ok(HttpResponse::Ok()
        .insert_header(("content-type", mime))
        .insert_header(("x-content-type-options", "nosniff"))
        .insert_header(("content-disposition", "inline"))
        // Nama berbasis uuid tidak pernah berganti isi.
        .insert_header(("cache-control", "public, max-age=31536000, immutable"))
        .no_chunking(size)
        .streaming(body))
}
