//! Alur file: upload multipart → storage → baris DB; akses pemilik atau `files.manage`.

use axum::{
    body::Body,
    extract::{
        Multipart,
        multipart::{Field, MultipartError},
    },
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use futures_util::TryStreamExt;
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    FileRecord, FileResponse, Storage, UploadPolicy, Visibility,
    key::{content_disposition, sanitize_name},
    repo::{FileRepository, NewFile},
};
use crate::{
    auth::AuthUser,
    error::{AppError, AppResult},
    pagination::PageQuery,
};

/// Permission untuk melihat/mengunduh/menghapus file milik siapa pun.
pub const MANAGE: &str = "files.manage";

#[derive(Clone)]
pub struct FileService {
    repo: FileRepository,
    storage: Storage,
}

impl FileService {
    pub fn new(pool: PgPool, storage: Storage) -> Self {
        Self {
            repo: FileRepository::new(pool),
            storage,
        }
    }

    /// Simpan tepat satu field `file` dari multipart memakai `policy`.
    /// Field lain tidak diterima; gunakan [`FileService::store_multipart_with`] untuk
    /// membaca field teks sebelum file (mis. `visibility`).
    pub async fn store_multipart(
        &self,
        payload: Multipart,
        policy: &UploadPolicy,
        actor: &AuthUser,
    ) -> AppResult<FileRecord> {
        self.store_multipart_with(
            payload,
            actor,
            |name, _| Err(AppError::BadRequest(format!("Field tidak dikenal: {name}"))),
            |_| Ok(policy.clone()),
        )
        .await
    }

    /// Seperti [`FileService::store_multipart`], tetapi field teks sebelum `file`
    /// diteruskan ke `on_text(name, value)` dan policy ditentukan setelahnya
    /// lewat `policy_for(actor)`.
    pub async fn store_multipart_with(
        &self,
        mut payload: Multipart,
        actor: &AuthUser,
        mut on_text: impl FnMut(&str, String) -> AppResult<()>,
        policy_for: impl FnOnce(&AuthUser) -> AppResult<UploadPolicy>,
    ) -> AppResult<FileRecord> {
        let bad = |m: &str| AppError::BadRequest(m.into());
        let mut policy_for = Some(policy_for);
        let mut record: Option<FileRecord> = None;

        let result: AppResult<()> = async {
            while let Some(field) = payload.next_field().await.map_err(multipart_error)? {
                let name = field.name().unwrap_or_default().to_string();
                if record.is_some() {
                    return Err(bad(
                        "Field `file` harus menjadi field terakhir dan hanya satu",
                    ));
                }
                if name != "file" {
                    let value = read_text(field).await?;
                    on_text(&name, value)?;
                    continue;
                }
                let original_name = sanitize_name(field.file_name().unwrap_or_default());
                let policy = (policy_for.take().expect("sekali"))(actor)?;
                let body = field.map_err(multipart_error);
                let stored = self.storage.put_stream(Box::pin(body), &policy).await?;
                let new = NewFile {
                    owner_id: actor.id,
                    driver: self.storage.driver(),
                    key: &stored.key,
                    visibility: policy.visibility(),
                    original_name: &original_name,
                    mime: stored.mime,
                    size_bytes: stored.size as i64,
                };
                match self.repo.insert(new).await {
                    Ok(r) => record = Some(r),
                    Err(e) => {
                        self.remove_object(&stored.key).await;
                        return Err(e.into());
                    }
                }
            }
            Ok(())
        }
        .await;

        match (result, record) {
            (Ok(()), Some(r)) => Ok(r),
            (Ok(()), None) => Err(bad("Field `file` wajib diisi")),
            (Err(e), Some(r)) => {
                // File sudah tersimpan tapi request ternyata tidak valid: batalkan.
                if self.repo.delete(r.id).await.is_ok() {
                    self.remove_object(&r.key).await;
                }
                Err(e)
            }
            (Err(e), None) => Err(e),
        }
    }

    pub async fn get(&self, id: Uuid, actor: &AuthUser) -> AppResult<FileRecord> {
        let file = self
            .repo
            .find(id)
            .await?
            .ok_or_else(|| AppError::NotFound("File tidak ditemukan".into()))?;
        if file.owner_id == Some(actor.id) || actor.can(MANAGE) {
            Ok(file)
        } else {
            Err(AppError::Forbidden(
                "Anda tidak berhak mengakses file ini".into(),
            ))
        }
    }

    /// File milik `actor`. Dengan `files.manage`: semua file, atau milik `owner_id`.
    pub async fn list(
        &self,
        actor: &AuthUser,
        owner_id: Option<Uuid>,
        page: &PageQuery,
    ) -> AppResult<(Vec<FileRecord>, i64)> {
        let owner = if actor.can(MANAGE) {
            owner_id
        } else if owner_id.is_none_or(|id| id == actor.id) {
            Some(actor.id)
        } else {
            return Err(AppError::Forbidden(
                "Butuh permission files.manage untuk melihat file user lain".into(),
            ));
        };
        Ok(self.repo.list(owner, page.limit(), page.offset()).await?)
    }

    /// Local: stream sebagai attachment. S3: 302 ke presigned URL ber-TTL pendek.
    pub async fn download(&self, id: Uuid, actor: &AuthUser) -> AppResult<Response> {
        let file = self.get(id, actor).await?;
        if let Some(url) = self
            .storage
            .signed_get_url(&file.key, &file.original_name)
            .await?
        {
            return Ok((StatusCode::FOUND, [(header::LOCATION, url)]).into_response());
        }
        let (body, size) = self.storage.open(&file.key).await?;
        Ok((
            [
                (header::CONTENT_TYPE, file.mime),
                (header::CONTENT_LENGTH, size.to_string()),
                (
                    header::CONTENT_DISPOSITION,
                    content_disposition(false, &file.original_name),
                ),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff".into()),
            ],
            Body::from_stream(body),
        )
            .into_response())
    }

    pub async fn delete(&self, id: Uuid, actor: &AuthUser) -> AppResult<()> {
        self.get(id, actor).await?;
        if let Some(key) = self.repo.delete(id).await? {
            self.remove_object(&key).await;
        }
        Ok(())
    }

    pub fn public_url(&self, f: &FileRecord) -> Option<String> {
        (f.visibility == Visibility::Public).then(|| self.storage.public_url(&f.key))
    }

    pub fn to_response(&self, f: FileRecord) -> FileResponse {
        FileResponse {
            url: self.public_url(&f),
            id: f.id,
            owner_id: f.owner_id,
            visibility: f.visibility,
            original_name: f.original_name,
            mime: f.mime,
            size_bytes: f.size_bytes,
            created_at: f.created_at,
        }
    }

    /// Objek yatim lebih aman daripada baris yang menunjuk objek hilang: gagal hapus hanya di-log.
    async fn remove_object(&self, key: &str) {
        if let Err(e) = self.storage.delete(key).await {
            tracing::warn!(error = %e, key, "gagal menghapus objek storage");
        }
    }
}

/// Field teks multipart, maksimal 64 byte.
async fn read_text(mut field: Field<'_>) -> AppResult<String> {
    const MAX: usize = 64;
    let mut buf = Vec::new();
    while let Some(chunk) = field.chunk().await.map_err(multipart_error)? {
        if buf.len() + chunk.len() > MAX {
            return Err(AppError::BadRequest("Field teks terlalu panjang".into()));
        }
        buf.extend_from_slice(&chunk);
    }
    String::from_utf8(buf).map_err(|_| AppError::BadRequest("Field teks bukan UTF-8".into()))
}

/// Body melewati batas → 413; selain itu multipart rusak/terputus → 400.
fn multipart_error(e: MultipartError) -> AppError {
    if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
        AppError::PayloadTooLarge("Ukuran upload melebihi batas".into())
    } else {
        AppError::BadRequest(format!("Multipart tidak valid: {}", e.body_text()))
    }
}
