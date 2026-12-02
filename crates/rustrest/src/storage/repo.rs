//! Metadata file di tabel `files`.

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use super::Visibility;
use crate::pagination::paginate;

#[derive(Debug, Clone)]
pub struct FileRecord {
    pub id: Uuid,
    pub owner_id: Option<Uuid>,
    pub driver: String,
    pub key: String,
    pub visibility: Visibility,
    pub original_name: String,
    pub mime: String,
    pub size_bytes: i64,
    pub created_at: DateTime<Utc>,
}

struct Row {
    id: Uuid,
    owner_id: Option<Uuid>,
    driver: String,
    key: String,
    visibility: String,
    original_name: String,
    mime: String,
    size_bytes: i64,
    created_at: DateTime<Utc>,
}

impl From<Row> for FileRecord {
    fn from(r: Row) -> Self {
        Self {
            id: r.id,
            owner_id: r.owner_id,
            driver: r.driver,
            key: r.key,
            // CHECK constraint menjamin hanya 'private' | 'public'.
            visibility: if r.visibility == "public" {
                Visibility::Public
            } else {
                Visibility::Private
            },
            original_name: r.original_name,
            mime: r.mime,
            size_bytes: r.size_bytes,
            created_at: r.created_at,
        }
    }
}

pub struct NewFile<'a> {
    pub owner_id: Uuid,
    pub driver: &'a str,
    pub key: &'a str,
    pub visibility: Visibility,
    pub original_name: &'a str,
    pub mime: &'a str,
    pub size_bytes: i64,
}

#[derive(Clone)]
pub struct FileRepository {
    pool: PgPool,
}

impl FileRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn insert(&self, f: NewFile<'_>) -> sqlx::Result<FileRecord> {
        sqlx::query_as!(
            Row,
            "INSERT INTO files (owner_id, driver, key, visibility, original_name, mime, size_bytes)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             RETURNING id, owner_id, driver, key, visibility, original_name, mime, size_bytes, created_at",
            f.owner_id,
            f.driver,
            f.key,
            f.visibility.as_str(),
            f.original_name,
            f.mime,
            f.size_bytes
        )
        .fetch_one(&self.pool)
        .await
        .map(Into::into)
    }

    pub async fn find(&self, id: Uuid) -> sqlx::Result<Option<FileRecord>> {
        sqlx::query_as!(
            Row,
            "SELECT id, owner_id, driver, key, visibility, original_name, mime, size_bytes, created_at
             FROM files WHERE id = $1",
            id
        )
        .fetch_optional(&self.pool)
        .await
        .map(|r| r.map(Into::into))
    }

    /// `owner_id = None` → semua file. Terbaru dulu.
    pub async fn list(
        &self,
        owner_id: Option<Uuid>,
        limit: i64,
        offset: i64,
    ) -> sqlx::Result<(Vec<FileRecord>, i64)> {
        let (rows, total) = paginate(
            sqlx::query_as!(
                Row,
                "SELECT id, owner_id, driver, key, visibility, original_name, mime, size_bytes, created_at
                 FROM files WHERE ($1::uuid IS NULL OR owner_id = $1)
                 ORDER BY created_at DESC LIMIT $2 OFFSET $3",
                owner_id,
                limit,
                offset
            )
            .fetch_all(&self.pool),
            sqlx::query_scalar!(
                r#"SELECT COUNT(*) AS "count!" FROM files WHERE ($1::uuid IS NULL OR owner_id = $1)"#,
                owner_id
            )
            .fetch_one(&self.pool),
        )
        .await?;
        Ok((rows.into_iter().map(Into::into).collect(), total))
    }

    /// Hapus baris; mengembalikan key objek bila baris ada.
    pub async fn delete(&self, id: Uuid) -> sqlx::Result<Option<String>> {
        sqlx::query_scalar!("DELETE FROM files WHERE id = $1 RETURNING key", id)
            .fetch_optional(&self.pool)
            .await
    }
}
