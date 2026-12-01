use std::sync::LazyLock;

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use chrono::Utc;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::dto::{LoginRequest, RegisterRequest, TokenResponse};
use crate::{
    config::SuperAdminSeed,
    error::{AppError, AppResult},
    rbac::domain::{DEFAULT_ROLE, SUPER_ADMIN_ROLE},
    users::{User, UserRepository},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: Uuid,
    pub iat: i64,
    pub exp: i64,
}

/// Hash dummy agar waktu respons login sama baik email terdaftar atau tidak
/// (mencegah user enumeration lewat timing).
static DUMMY_HASH: LazyLock<String> = LazyLock::new(|| {
    Argon2::default()
        .hash_password(b"dummy-password-for-timing")
        .expect("argon2 hash")
        .to_string()
});

#[derive(Clone)]
pub struct AuthService {
    users: UserRepository,
    encoding: EncodingKey,
    decoding: DecodingKey,
    ttl_minutes: i64,
}

impl AuthService {
    pub fn new(users: UserRepository, secret: &str, ttl_minutes: i64) -> Self {
        Self {
            users,
            encoding: EncodingKey::from_secret(secret.as_bytes()).expect("JWT secret tidak valid"),
            decoding: DecodingKey::from_secret(secret.as_bytes()).expect("JWT secret tidak valid"),
            ttl_minutes,
        }
    }

    pub async fn register(&self, req: RegisterRequest) -> AppResult<User> {
        let hash = hash_password(req.password).await?;
        // Pendaftaran publik selalu mendapat role default; role lain diberikan lewat API RBAC.
        self.users
            .create_with_role(&req.email, &req.name, &hash, DEFAULT_ROLE)
            .await
            .map_err(|e| match AppError::from(e) {
                AppError::Conflict(_) => AppError::Conflict("Email sudah terdaftar".into()),
                other => other,
            })
    }

    /// Pastikan akun super-admin bawaan ada. Hash hanya dihitung bila akun belum ada.
    pub async fn ensure_superadmin(&self, seed: &SuperAdminSeed) -> AppResult<bool> {
        let hash = match self.users.find_by_email(&seed.email).await? {
            Some(user) => user.password_hash,
            None => hash_password(seed.password.clone()).await?,
        };
        Ok(self
            .users
            .ensure_with_role(&seed.email, &seed.name, &hash, SUPER_ADMIN_ROLE)
            .await?)
    }

    pub async fn login(&self, req: LoginRequest) -> AppResult<TokenResponse> {
        let user = self.users.find_by_email(&req.email).await?;
        let stored = user
            .as_ref()
            .map(|u| u.password_hash.clone())
            .unwrap_or_else(|| DUMMY_HASH.clone());
        let valid = verify_password(req.password, stored).await?;

        match user {
            Some(user) if valid => {
                let access_token = self.issue_token(&user)?;
                Ok(TokenResponse {
                    access_token,
                    token_type: "Bearer",
                    expires_in: self.ttl_minutes * 60,
                    user: user.into(),
                })
            }
            _ => Err(AppError::Unauthorized("Email atau password salah".into())),
        }
    }

    pub async fn me(&self, user_id: Uuid) -> AppResult<User> {
        self.users
            .find_by_id(user_id)
            .await?
            .ok_or_else(|| AppError::Unauthorized("Akun tidak ditemukan".into()))
    }

    pub fn verify_token(&self, token: &str) -> AppResult<Claims> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.leeway = 30;
        decode::<Claims>(token, &self.decoding, &validation)
            .map(|d| d.claims)
            .map_err(|_| AppError::Unauthorized("Token tidak valid atau kedaluwarsa".into()))
    }

    fn issue_token(&self, user: &User) -> AppResult<String> {
        let now = Utc::now().timestamp();
        let claims = Claims {
            sub: user.id,
            iat: now,
            exp: now + self.ttl_minutes * 60,
        };
        encode(&Header::new(Algorithm::HS256), &claims, &self.encoding)
            .map_err(|e| AppError::Internal(format!("jwt encode: {e}")))
    }
}

/// Argon2 berat CPU → dijalankan di thread pool blocking agar tidak menahan worker async.
async fn hash_password(password: String) -> AppResult<String> {
    actix_web::web::block(move || {
        Argon2::default()
            .hash_password(password.as_bytes())
            .map(|h| h.to_string())
            .map_err(|e| AppError::Internal(format!("argon2 hash: {e}")))
    })
    .await?
}

async fn verify_password(password: String, hash: String) -> AppResult<bool> {
    actix_web::web::block(move || {
        let parsed = PasswordHash::new(&hash)
            .map_err(|e| AppError::Internal(format!("argon2 parse: {e}")))?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok())
    })
    .await?
}
