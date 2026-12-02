use serde::Deserialize;
use validator::Validate;

use crate::validation::ValidatedRequest;

/// `PUT /users/{id}/password` (admin). Aturan panjang sama dengan registrasi.
#[derive(Debug, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct ResetPasswordRequest {
    #[validate(length(min = 8, max = 128, message = "panjang 8-128 karakter"))]
    pub password: String,
}

impl ValidatedRequest for ResetPasswordRequest {}

/// `PUT /users/{id}/status`.
#[derive(Debug, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct SetStatusRequest {
    pub disabled: bool,
}

impl ValidatedRequest for SetStatusRequest {}
