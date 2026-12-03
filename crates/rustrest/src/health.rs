use axum::{
    Extension, Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

use crate::ctx::Ctx;

/// Liveness + readiness: 200 bila database bisa dijangkau, 503 bila tidak.
pub async fn health(Extension(ctx): Extension<Ctx>) -> Response {
    let db_ok = sqlx::query("SELECT 1").execute(&ctx.pool).await.is_ok();
    let body = Json(json!({
        "status": if db_ok { "success" } else { "error" },
        "message": if db_ok { "OK" } else { "Database tidak tersedia" },
        "data": { "database": if db_ok { "up" } else { "down" } },
    }));
    if db_ok {
        (StatusCode::OK, body).into_response()
    } else {
        tracing::warn!("health check: database down");
        (StatusCode::SERVICE_UNAVAILABLE, body).into_response()
    }
}
