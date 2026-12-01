//! Aturan upload per route: tipe yang diizinkan, batas ukuran, visibility.

use super::Visibility;

pub const IMAGES: &[&str] = &["image/jpeg", "image/png", "image/webp", "image/gif"];
pub const DOCUMENTS: &[&str] = &["application/pdf"];

/// Batas default policy (batas global `UPLOAD_MAX_BYTES` tetap berlaku).
const DEFAULT_MAX_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct UploadPolicy {
    pub(crate) max_bytes: u64,
    pub(crate) allowed: Vec<&'static str>,
    pub(crate) visibility: Visibility,
}

impl UploadPolicy {
    /// jpeg, png, webp, gif.
    pub fn images() -> Self {
        Self::of(IMAGES)
    }

    /// pdf.
    pub fn documents() -> Self {
        Self::of(DOCUMENTS)
    }

    /// Daftar mime sendiri. Hanya tipe yang dikenali `detect` yang bisa lolos,
    /// jadi SVG/HTML tetap ditolak walau dicantumkan.
    pub fn of(mimes: &[&'static str]) -> Self {
        Self {
            max_bytes: DEFAULT_MAX_BYTES,
            allowed: mimes.to_vec(),
            visibility: Visibility::Private,
        }
    }

    /// Tambah tipe ke daftar yang diizinkan.
    pub fn allow(mut self, mimes: &[&'static str]) -> Self {
        self.allowed.extend_from_slice(mimes);
        self
    }

    pub fn max_bytes(mut self, n: u64) -> Self {
        self.max_bytes = n;
        self
    }

    pub fn public(mut self) -> Self {
        self.visibility = Visibility::Public;
        self
    }

    pub fn visibility(&self) -> Visibility {
        self.visibility
    }

    pub fn allows(&self, mime: &str) -> bool {
        self.allowed.contains(&mime)
    }
}
