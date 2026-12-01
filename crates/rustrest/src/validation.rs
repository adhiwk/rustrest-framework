//! Normalisasi + validasi DTO sebelum menyentuh service atau database.

use validator::{Validate, ValidationError};

use crate::error::AppResult;

/// Normalisasi (trim, lowercase, sanitasi) lalu validasi.
pub trait ValidatedRequest: Validate + Sized {
    fn normalize(self) -> Self {
        self
    }

    fn into_valid(self) -> AppResult<Self> {
        let v = self.normalize();
        v.validate()?;
        Ok(v)
    }
}

/// Teks satu baris: tanpa karakter kontrol dan tanpa `<`/`>` (mencegah injeksi HTML).
pub fn plain_text(value: &str) -> Result<(), ValidationError> {
    if value
        .chars()
        .any(|c| c.is_control() || c == '<' || c == '>')
    {
        let mut e = ValidationError::new("plain_text");
        e.message = Some("tidak boleh mengandung karakter kontrol atau '<' '>'".into());
        return Err(e);
    }
    Ok(())
}
