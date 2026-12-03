//! Extractor JSON/path/query dengan pesan error seragam (`AppError` → JSON).
//!
//! Pakai ini (atau `rustrest::prelude::*`) sebagai pengganti `axum::Json`,
//! `axum::extract::Path`, dan `axum::extract::Query` di handler. Batas ukuran body
//! JSON diatur global oleh router (lihat [`MAX_JSON_BYTES`]).

use axum::extract::{FromRequest, FromRequestParts};

use crate::error::AppError;

/// Batas ukuran body request (selain upload file).
pub const MAX_JSON_BYTES: usize = 64 * 1024;

/// Body JSON. Wajib `Content-Type: application/json`.
#[derive(Debug, FromRequest)]
#[from_request(via(axum::Json), rejection(AppError))]
pub struct Json<T>(pub T);

/// Parameter path, mis. `/{id}`.
#[derive(Debug, FromRequestParts)]
#[from_request(via(axum::extract::Path), rejection(AppError))]
pub struct Path<T>(pub T);

/// Query string, mis. `?page=1&per_page=20`.
#[derive(Debug, FromRequestParts)]
#[from_request(via(axum::extract::Query), rejection(AppError))]
pub struct Query<T>(pub T);
