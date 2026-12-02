use serde::{Deserialize, Serialize};
use validator::Validate;

use crate::{
    users::UserResponse,
    validation::{ValidatedRequest, plain_text},
};

#[derive(Debug, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct RegisterRequest {
    #[validate(email(message = "format email tidak valid"), length(max = 254))]
    pub email: String,
    #[validate(
        length(min = 1, max = 100, message = "panjang 1-100 karakter"),
        custom(function = "plain_text")
    )]
    pub name: String,
    #[validate(length(min = 8, max = 128, message = "panjang 8-128 karakter"))]
    pub password: String,
}

impl ValidatedRequest for RegisterRequest {
    fn normalize(mut self) -> Self {
        self.email = self.email.trim().to_lowercase();
        self.name = self.name.trim().to_string();
        self
    }
}

#[derive(Debug, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct LoginRequest {
    #[validate(email(message = "format email tidak valid"), length(max = 254))]
    pub email: String,
    #[validate(length(min = 1, max = 128, message = "wajib diisi"))]
    pub password: String,
}

impl ValidatedRequest for LoginRequest {
    fn normalize(mut self) -> Self {
        self.email = self.email.trim().to_lowercase();
        self
    }
}

/// `PUT /auth/password`. Aturan panjang password baru sama dengan registrasi.
#[derive(Debug, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct ChangePasswordRequest {
    #[validate(length(min = 1, max = 128, message = "wajib diisi"))]
    pub current_password: String,
    #[validate(length(min = 8, max = 128, message = "panjang 8-128 karakter"))]
    pub new_password: String,
}

impl ValidatedRequest for ChangePasswordRequest {}

#[derive(Debug, Serialize)]
pub struct TokenResponse {
    pub access_token: String,
    pub token_type: &'static str,
    pub expires_in: i64,
    pub user: UserResponse,
}

/// Profil user login beserta role dan seluruh permission efektifnya.
#[derive(Debug, Serialize)]
pub struct MeResponse {
    #[serde(flatten)]
    pub user: UserResponse,
    pub roles: Vec<String>,
    pub permissions: Vec<String>,
}
