use std::sync::LazyLock;

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use chrono::Utc;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::dto::{ChangePasswordRequest, LoginRequest, RegisterRequest, TokenResponse};
use crate::{
    auth::AuthUser,
    config::SuperAdminSeed,
    error::{AppError, AppResult},
    rbac::domain::{DEFAULT_ROLE, SUPER_ADMIN_ROLE},
    users::{User, UserRepository, service::manageable_target},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: Uuid,
    pub iat: i64,
    pub exp: i64,
    /// `users.token_version` saat token dibuat. Token tanpa `ver` (dibuat sebelum
    /// fitur ini) dianggap versi 0, sama dengan default kolom.
    #[serde(default)]
    pub ver: i32,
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

    /// Buat akun super-admin bawaan bila email belum terdaftar; `true` bila dibuat.
    ///
    /// Akun yang sudah ada TIDAK diubah (password maupun role). Mempromosikannya
    /// berarti siapa pun yang lebih dulu mendaftar dengan email ini (memakai password
    /// miliknya) menjadi super-admin, dan demosi yang disengaja batal setiap restart.
    pub async fn ensure_superadmin(&self, seed: &SuperAdminSeed) -> AppResult<bool> {
        if self.users.find_by_email(&seed.email).await?.is_some() {
            return Ok(false);
        }
        let hash = hash_password(seed.password.clone()).await?;
        match self
            .users
            .create_with_role(&seed.email, &seed.name, &hash, SUPER_ADMIN_ROLE)
            .await
        {
            Ok(_) => Ok(true),
            Err(e) => match AppError::from(e) {
                // Instance lain yang start bersamaan sudah membuatnya.
                AppError::Conflict(_) => Ok(false),
                other => Err(other),
            },
        }
    }

    pub async fn login(&self, req: LoginRequest) -> AppResult<TokenResponse> {
        let user = self.users.find_by_email(&req.email).await?;
        let stored = user
            .as_ref()
            .map(|u| u.password_hash.clone())
            .unwrap_or_else(|| DUMMY_HASH.clone());
        let valid = verify_password(req.password, stored).await?;

        match user {
            // Status nonaktif hanya diungkap ke pemilik password yang benar.
            Some(user) if valid && user.disabled_at.is_some() => {
                Err(AppError::Forbidden("Akun dinonaktifkan".into()))
            }
            Some(user) if valid => self.token_response(user),
            _ => Err(AppError::Unauthorized("Email atau password salah".into())),
        }
    }

    /// Ganti password sendiri. Semua token lama (termasuk yang dipakai request ini)
    /// dicabut; token baru dikembalikan agar sesi saat ini tetap berjalan.
    pub async fn change_password(
        &self,
        user_id: Uuid,
        req: ChangePasswordRequest,
    ) -> AppResult<TokenResponse> {
        let user = self.me(user_id).await?;
        if !verify_password(req.current_password, user.password_hash).await? {
            return Err(AppError::Validation(
                [(
                    "current_password".into(),
                    vec!["password saat ini salah".into()],
                )]
                .into(),
            ));
        }
        let hash = hash_password(req.new_password).await?;
        let user = self.users.update_password(user_id, &hash).await?;
        self.token_response(user)
    }

    /// Admin mengganti password user lain; semua token user itu dicabut.
    pub async fn reset_password(
        &self,
        actor: &AuthUser,
        user_id: Uuid,
        password: String,
    ) -> AppResult<User> {
        manageable_target(&self.users, actor, user_id).await?;
        let hash = hash_password(password).await?;
        Ok(self.users.update_password(user_id, &hash).await?)
    }

    /// Logout dari semua perangkat: semua token user langsung tidak berlaku.
    pub async fn revoke_tokens(&self, user_id: Uuid) -> AppResult<()> {
        Ok(self.users.revoke_tokens(user_id).await?)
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

    fn token_response(&self, user: User) -> AppResult<TokenResponse> {
        let now = Utc::now().timestamp();
        let claims = Claims {
            sub: user.id,
            iat: now,
            exp: now + self.ttl_minutes * 60,
            ver: user.token_version,
        };
        let access_token = encode(&Header::new(Algorithm::HS256), &claims, &self.encoding)
            .map_err(|e| AppError::Internal(format!("jwt encode: {e}")))?;
        Ok(TokenResponse {
            access_token,
            token_type: "Bearer",
            expires_in: self.ttl_minutes * 60,
            user: user.into(),
        })
    }
}

/// Argon2 berat CPU → dijalankan di thread pool blocking agar tidak menahan worker async.
async fn hash_password(password: String) -> AppResult<String> {
    tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(password.as_bytes())
            .map(|h| h.to_string())
            .map_err(|e| AppError::Internal(format!("argon2 hash: {e}")))
    })
    .await?
}

async fn verify_password(password: String, hash: String) -> AppResult<bool> {
    tokio::task::spawn_blocking(move || {
        let parsed = PasswordHash::new(&hash)
            .map_err(|e| AppError::Internal(format!("argon2 parse: {e}")))?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok())
    })
    .await?
}
