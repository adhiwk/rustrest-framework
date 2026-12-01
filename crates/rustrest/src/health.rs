use actix_web::{HttpResponse, web};
use serde_json::json;

use crate::ctx::Ctx;

/// Liveness + readiness: 200 bila database bisa dijangkau, 503 bila tidak.
pub async fn health(state: web::Data<Ctx>) -> HttpResponse {
    let db_ok = sqlx::query("SELECT 1").execute(&state.pool).await.is_ok();
    let body = json!({
        "status": if db_ok { "success" } else { "error" },
        "message": if db_ok { "OK" } else { "Database tidak tersedia" },
        "data": { "database": if db_ok { "up" } else { "down" } },
    });
    if db_ok {
        HttpResponse::Ok().json(body)
    } else {
        tracing::warn!("health check: database down");
        HttpResponse::ServiceUnavailable().json(body)
    }
}
