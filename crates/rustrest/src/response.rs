//! Kontrak respons JSON yang seragam.
//!
//! Sukses: `{ "status": "success", "message": "...", "data": {...}, "meta"?: {...} }`
//! Gagal:  `{ "status": "error", "message": "...", "errors"?: { field: [..] } }`

use actix_web::{HttpResponse, http::StatusCode};
use serde::Serialize;

#[derive(Serialize)]
pub struct ApiResponse<T: Serialize> {
    pub status: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<PageMeta>,
}

#[derive(Serialize)]
pub struct PageMeta {
    pub page: u32,
    pub per_page: u32,
    pub total: i64,
}

pub fn success<T: Serialize>(status: StatusCode, message: &str, data: T) -> HttpResponse {
    HttpResponse::build(status).json(ApiResponse {
        status: "success",
        message: message.into(),
        data: Some(data),
        meta: None,
    })
}

pub fn ok<T: Serialize>(message: &str, data: T) -> HttpResponse {
    success(StatusCode::OK, message, data)
}

pub fn paginated<T: Serialize>(message: &str, data: T, meta: PageMeta) -> HttpResponse {
    HttpResponse::Ok().json(ApiResponse {
        status: "success",
        message: message.into(),
        data: Some(data),
        meta: Some(meta),
    })
}

pub fn no_content() -> HttpResponse {
    HttpResponse::NoContent().finish()
}
