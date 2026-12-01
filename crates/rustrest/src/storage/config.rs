//! Konfigurasi storage dari environment.

use std::{path::PathBuf, time::Duration};

#[derive(Debug, Clone)]
pub enum StorageDriver {
    Local {
        root: PathBuf,
    },
    /// Kredensial dibaca `object_store` dari `AWS_ACCESS_KEY_ID` / `AWS_SECRET_ACCESS_KEY`
    /// (dan variabel AWS standar lain).
    S3 {
        bucket: String,
        region: String,
        /// Untuk MinIO/R2/dll. Bila diset, request memakai path-style.
        endpoint: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub struct StorageConfig {
    pub driver: StorageDriver,
    /// Base URL file publik (tanpa `/` di akhir).
    pub public_base_url: String,
    /// Batas global ukuran upload; policy per route tidak bisa melampauinya.
    pub upload_max_bytes: u64,
    /// Masa berlaku presigned URL unduhan (S3).
    pub download_url_ttl: Duration,
    /// Upload dibatalkan bila client tidak mengirim data selama ini.
    pub upload_idle_timeout: Duration,
}

impl StorageConfig {
    /// `get` membaca variabel (biasanya `|k| std::env::var(k).ok()`).
    pub fn from_vars(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let var = |k: &str| {
            get(k)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let num = |k: &str, default: u64| -> Result<u64, String> {
            var(k).map_or(Ok(default), |v| {
                v.parse().map_err(|_| format!("{k} tidak valid: {v}"))
            })
        };

        let driver = match var("STORAGE_DRIVER").as_deref().unwrap_or("local") {
            "local" => StorageDriver::Local {
                root: var("STORAGE_LOCAL_ROOT")
                    .unwrap_or_else(|| "./storage".into())
                    .into(),
            },
            "s3" => StorageDriver::S3 {
                bucket: var("S3_BUCKET").ok_or("S3_BUCKET wajib diset bila STORAGE_DRIVER=s3")?,
                region: var("S3_REGION").unwrap_or_else(|| "us-east-1".into()),
                endpoint: var("S3_ENDPOINT"),
            },
            other => return Err(format!("STORAGE_DRIVER tidak valid: {other} (local|s3)")),
        };
        let public_base_url = match (&driver, var("STORAGE_PUBLIC_BASE_URL")) {
            (_, Some(url)) => url,
            (StorageDriver::Local { .. }, None) => "/storage".into(),
            (StorageDriver::S3 { .. }, None) => {
                return Err(
                    "STORAGE_PUBLIC_BASE_URL wajib diset bila STORAGE_DRIVER=s3 (URL bucket/CDN)"
                        .into(),
                );
            }
        };
        let upload_max_bytes = num("UPLOAD_MAX_BYTES", 10 * 1024 * 1024)?;
        if upload_max_bytes == 0 {
            return Err("UPLOAD_MAX_BYTES harus > 0".into());
        }
        Ok(Self {
            driver,
            public_base_url: public_base_url.trim_end_matches('/').to_string(),
            upload_max_bytes,
            download_url_ttl: Duration::from_secs(num("DOWNLOAD_URL_TTL_SECS", 300)?),
            upload_idle_timeout: Duration::from_secs(num("UPLOAD_IDLE_TIMEOUT_SECS", 30)?.max(1)),
        })
    }
}
