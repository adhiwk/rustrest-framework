use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use super::Visibility;

/// Metadata file untuk client. `key`/`driver` sengaja tidak diekspos.
#[derive(Debug, Serialize)]
pub struct FileResponse {
    pub id: Uuid,
    pub owner_id: Option<Uuid>,
    pub visibility: Visibility,
    pub original_name: String,
    pub mime: String,
    pub size_bytes: i64,
    pub created_at: DateTime<Utc>,
    /// Hanya untuk file publik.
    pub url: Option<String>,
}
