//! Konfigurasi extractor JSON/path/query: batas ukuran + pesan error seragam.

use actix_web::{error, web};

use crate::error::AppError;

const MAX_JSON_BYTES: usize = 64 * 1024;

pub fn json_config() -> web::JsonConfig {
    web::JsonConfig::default()
        .limit(MAX_JSON_BYTES)
        .error_handler(|err, _| {
            let msg = match &err {
                error::JsonPayloadError::ContentType => {
                    "Content-Type harus application/json".to_string()
                }
                error::JsonPayloadError::Overflow { .. }
                | error::JsonPayloadError::OverflowKnownLength { .. } => {
                    "Payload terlalu besar".to_string()
                }
                error::JsonPayloadError::Deserialize(e) => format!("JSON tidak valid: {e}"),
                _ => "Body request tidak valid".to_string(),
            };
            AppError::BadRequest(msg).into()
        })
}

pub fn path_config() -> web::PathConfig {
    web::PathConfig::default()
        .error_handler(|_, _| AppError::BadRequest("Parameter path tidak valid".into()).into())
}

pub fn query_config() -> web::QueryConfig {
    web::QueryConfig::default()
        .error_handler(|_, _| AppError::BadRequest("Query string tidak valid".into()).into())
}
