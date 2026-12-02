use serde::Deserialize;
use validator::Validate;

use crate::{response::PageMeta, validation::ValidatedRequest};

#[derive(Debug, Deserialize, Validate)]
pub struct PageQuery {
    #[validate(range(min = 1, max = 100000, message = "page minimal 1"))]
    #[serde(default = "default_page")]
    pub page: u32,
    #[validate(range(min = 1, max = 100, message = "per_page 1-100"))]
    #[serde(default = "default_per_page")]
    pub per_page: u32,
}

fn default_page() -> u32 {
    1
}
fn default_per_page() -> u32 {
    20
}

impl ValidatedRequest for PageQuery {}

impl PageQuery {
    pub fn limit(&self) -> i64 {
        self.per_page as i64
    }
    pub fn offset(&self) -> i64 {
        (self.page as i64 - 1) * self.per_page as i64
    }

    /// `meta` untuk [`crate::response::paginated`].
    pub fn meta(&self, total: i64) -> PageMeta {
        PageMeta {
            page: self.page,
            per_page: self.per_page,
            total,
        }
    }
}

/// Jalankan query halaman dan query total secara paralel.
/// Konsistensi antar keduanya tidak dijamin (sama seperti sebelumnya); cukup untuk paginasi.
pub async fn paginate<T>(
    rows: impl Future<Output = sqlx::Result<Vec<T>>>,
    total: impl Future<Output = sqlx::Result<i64>>,
) -> sqlx::Result<(Vec<T>, i64)> {
    futures_util::try_join!(rows, total)
}
