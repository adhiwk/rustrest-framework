//! Konfigurasi aplikasi dari environment variable (tidak ada secret di kode).
//!
//! Urutan pemuatan: `.env.{APP_ENV}` lalu `.env` (keduanya opsional, tidak
//! menimpa variabel yang sudah diset oleh systemd/container).

use std::{env, net::IpAddr, str::FromStr};

use crate::storage::{StorageConfig, policy};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEnv {
    Development,
    Staging,
    Production,
}

impl FromStr for AppEnv {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "development" | "dev" => Ok(Self::Development),
            "staging" => Ok(Self::Staging),
            "production" | "prod" => Ok(Self::Production),
            other => Err(format!("APP_ENV tidak valid: {other}")),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub app_env: AppEnv,
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub db_max_connections: u32,
    pub db_min_connections: u32,
    pub db_acquire_timeout_secs: u64,
    pub run_migrations: bool,
    pub jwt_secret: String,
    pub jwt_ttl_minutes: i64,
    /// `POST /auth/register` dipasang (`AUTH_REGISTRATION`). Matikan untuk aplikasi
    /// internal yang akunnya dibuat admin.
    pub auth_registration: bool,
    pub cors_allowed_origins: Vec<String>,
    pub rate_limit_per_second: u64,
    pub rate_limit_burst: u32,
    pub auth_rate_limit_per_minute: u64,
    pub auth_rate_limit_burst: u32,
    /// IP reverse proxy yang dipercaya untuk header `X-Real-IP`.
    pub trusted_proxies: Vec<IpAddr>,
    pub json_logs: bool,
    /// Akun super-admin bawaan; dibuat saat start bila belum ada.
    pub superadmin: Option<SuperAdminSeed>,
    pub storage: StorageConfig,
    /// Tipe yang diterima route `POST /files` (`UPLOAD_ALLOWED=images,documents`).
    pub upload_allowed: Vec<&'static str>,
    pub upload_rate_limit_per_minute: u64,
    pub upload_rate_limit_burst: u32,
}

#[derive(Clone)]
pub struct SuperAdminSeed {
    pub email: String,
    pub name: String,
    pub password: String,
}

// Debug manual agar password tidak pernah ikut tercetak di log.
impl std::fmt::Debug for SuperAdminSeed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SuperAdminSeed")
            .field("email", &self.email)
            .field("name", &self.name)
            .field("password", &"***")
            .finish()
    }
}

impl SuperAdminSeed {
    /// `SUPERADMIN_EMAIL` + `SUPERADMIN_PASSWORD` (keduanya atau tidak sama sekali),
    /// `SUPERADMIN_NAME` opsional. Aturan validasi sama dengan registrasi publik.
    fn from_env() -> Result<Option<Self>, String> {
        use validator::ValidateEmail;
        let email = env::var("SUPERADMIN_EMAIL")
            .ok()
            .filter(|v| !v.trim().is_empty());
        let password = env::var("SUPERADMIN_PASSWORD")
            .ok()
            .filter(|v| !v.is_empty());
        let (email, password) = match (email, password) {
            (None, None) => return Ok(None),
            (Some(e), Some(p)) => (e.trim().to_lowercase(), p),
            _ => {
                return Err(
                    "SUPERADMIN_EMAIL dan SUPERADMIN_PASSWORD harus diset bersamaan".into(),
                );
            }
        };
        if email.len() > 254 || !email.validate_email() {
            return Err("SUPERADMIN_EMAIL tidak valid".into());
        }
        if !(8..=128).contains(&password.chars().count()) {
            return Err("SUPERADMIN_PASSWORD harus 8-128 karakter".into());
        }
        let name = env::var("SUPERADMIN_NAME")
            .map(|n| n.trim().to_string())
            .unwrap_or_default();
        let name = if name.is_empty() {
            "Super Admin".into()
        } else {
            name
        };
        if name.chars().count() > 100 {
            return Err("SUPERADMIN_NAME maksimal 100 karakter".into());
        }
        Ok(Some(Self {
            email,
            name,
            password,
        }))
    }
}

/// Baca `APP_ENV` lalu muat `.env.{APP_ENV}` dan `.env` (bila ada).
pub fn load_env() -> Result<AppEnv, String> {
    let app_env: AppEnv = env::var("APP_ENV")
        .unwrap_or_else(|_| "development".into())
        .parse()?;
    let env_file = match app_env {
        AppEnv::Development => ".env.development",
        AppEnv::Staging => ".env.staging",
        AppEnv::Production => ".env.production",
    };
    dotenvy::from_filename(env_file).ok();
    dotenvy::dotenv().ok();
    Ok(app_env)
}

/// URL untuk perintah `migrate`: kredensial owner schema (hak DDL).
/// Fallback ke `DATABASE_URL` untuk development dengan satu user DB.
pub fn migration_database_url() -> Result<String, String> {
    env::var("MIGRATION_DATABASE_URL").or_else(|_| required("DATABASE_URL"))
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let app_env = load_env()?;

        let jwt_secret = required("JWT_SECRET")?;
        if jwt_secret.len() < 32 {
            return Err("JWT_SECRET minimal 32 karakter".into());
        }

        let jwt_ttl_minutes: i64 = parse_or("JWT_TTL_MINUTES", 60)?;
        if jwt_ttl_minutes <= 0 {
            return Err("JWT_TTL_MINUTES harus > 0".into());
        }

        let cors_allowed_origins: Vec<String> = env::var("CORS_ALLOWED_ORIGINS")
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if cors_allowed_origins.iter().any(|o| o == "*") {
            return Err(
                "CORS_ALLOWED_ORIGINS tidak boleh '*'; sebutkan origin secara eksplisit".into(),
            );
        }

        let trusted_proxies = env::var("TRUSTED_PROXIES")
            .unwrap_or_else(|_| "127.0.0.1,::1".into())
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| {
                s.parse::<IpAddr>()
                    .map_err(|e| format!("TRUSTED_PROXIES '{s}': {e}"))
            })
            .collect::<Result<Vec<_>, _>>()?;

        Ok(Self {
            app_env,
            host: env::var("HOST").unwrap_or_else(|_| "127.0.0.1".into()),
            port: parse_or("PORT", 8080)?,
            database_url: required("DATABASE_URL")?,
            db_max_connections: parse_or("DB_MAX_CONNECTIONS", 10)?,
            db_min_connections: parse_or("DB_MIN_CONNECTIONS", 1)?,
            db_acquire_timeout_secs: parse_or("DB_ACQUIRE_TIMEOUT_SECS", 5)?,
            // Default: hanya development yang migrasi otomatis saat start.
            run_migrations: parse_or("RUN_MIGRATIONS", app_env == AppEnv::Development)?,
            jwt_secret,
            jwt_ttl_minutes,
            auth_registration: parse_or("AUTH_REGISTRATION", true)?,
            cors_allowed_origins,
            rate_limit_per_second: parse_or("RATE_LIMIT_PER_SECOND", 10)?,
            rate_limit_burst: parse_or("RATE_LIMIT_BURST", 30)?,
            auth_rate_limit_per_minute: parse_or("AUTH_RATE_LIMIT_PER_MINUTE", 10)?,
            auth_rate_limit_burst: parse_or("AUTH_RATE_LIMIT_BURST", 5)?,
            trusted_proxies,
            json_logs: parse_or("LOG_JSON", app_env == AppEnv::Production)?,
            superadmin: SuperAdminSeed::from_env()?,
            storage: StorageConfig::from_vars(|k| env::var(k).ok())?,
            upload_allowed: parse_upload_allowed(
                &env::var("UPLOAD_ALLOWED").unwrap_or_else(|_| "images,documents".into()),
            )?,
            upload_rate_limit_per_minute: parse_or("UPLOAD_RATE_LIMIT_PER_MINUTE", 30)?,
            upload_rate_limit_burst: parse_or("UPLOAD_RATE_LIMIT_BURST", 10)?,
        })
    }
}

fn required(key: &str) -> Result<String, String> {
    env::var(key).map_err(|_| format!("environment variable {key} wajib diset"))
}

fn parse_or<T: FromStr>(key: &str, default: T) -> Result<T, String> {
    match env::var(key) {
        Ok(v) => v.parse().map_err(|_| format!("{key} tidak valid: {v}")),
        Err(_) => Ok(default),
    }
}

/// `images,documents` → daftar mime dari preset `UploadPolicy`.
fn parse_upload_allowed(raw: &str) -> Result<Vec<&'static str>, String> {
    let mut out = Vec::new();
    for item in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        match item {
            "images" => out.extend_from_slice(policy::IMAGES),
            "documents" => out.extend_from_slice(policy::DOCUMENTS),
            other => {
                return Err(format!(
                    "UPLOAD_ALLOWED tidak valid: {other} (images|documents)"
                ));
            }
        }
    }
    if out.is_empty() {
        return Err("UPLOAD_ALLOWED tidak boleh kosong".into());
    }
    Ok(out)
}
