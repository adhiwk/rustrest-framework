use axum::{Extension, http::StatusCode, response::Response};

use super::{
    AuthUser,
    dto::{ChangePasswordRequest, LoginRequest, MeResponse, RegisterRequest},
};
use crate::{
    ctx::Ctx, error::AppResult, http::Json, response, users::UserResponse,
    validation::ValidatedRequest,
};

pub async fn register(
    Extension(ctx): Extension<Ctx>,
    Json(body): Json<RegisterRequest>,
) -> AppResult<Response> {
    let user = ctx.auth.register(body.into_valid()?).await?;
    Ok(response::success(
        StatusCode::CREATED,
        "Registrasi berhasil",
        UserResponse::from(user),
    ))
}

pub async fn login(
    Extension(ctx): Extension<Ctx>,
    Json(body): Json<LoginRequest>,
) -> AppResult<Response> {
    let token = ctx.auth.login(body.into_valid()?).await?;
    Ok(response::ok("Login berhasil", token))
}

pub async fn me(Extension(ctx): Extension<Ctx>, actor: AuthUser) -> AppResult<Response> {
    let user = ctx.auth.me(actor.id).await?;
    let mut permissions: Vec<String> = actor.permissions.into_iter().collect();
    permissions.sort();
    Ok(response::ok(
        "OK",
        MeResponse {
            user: user.into(),
            roles: actor.roles,
            permissions,
        },
    ))
}

pub async fn change_password(
    Extension(ctx): Extension<Ctx>,
    actor: AuthUser,
    Json(body): Json<ChangePasswordRequest>,
) -> AppResult<Response> {
    let token = ctx
        .auth
        .change_password(actor.id, body.into_valid()?)
        .await?;
    Ok(response::ok("Password diperbarui", token))
}

/// Mencabut semua token milik user (semua perangkat).
pub async fn logout(Extension(ctx): Extension<Ctx>, actor: AuthUser) -> AppResult<Response> {
    ctx.auth.revoke_tokens(actor.id).await?;
    Ok(response::no_content())
}
