use actix_web::{HttpResponse, http::StatusCode, web};

use super::{
    AuthUser,
    dto::{ChangePasswordRequest, LoginRequest, MeResponse, RegisterRequest},
};
use crate::{
    ctx::Ctx, error::AppResult, response, users::UserResponse, validation::ValidatedRequest,
};

pub async fn register(
    state: web::Data<Ctx>,
    body: web::Json<RegisterRequest>,
) -> AppResult<HttpResponse> {
    let req = body.into_inner().into_valid()?;
    let user = state.auth.register(req).await?;
    Ok(response::success(
        StatusCode::CREATED,
        "Registrasi berhasil",
        UserResponse::from(user),
    ))
}

pub async fn login(
    state: web::Data<Ctx>,
    body: web::Json<LoginRequest>,
) -> AppResult<HttpResponse> {
    let req = body.into_inner().into_valid()?;
    let token = state.auth.login(req).await?;
    Ok(response::ok("Login berhasil", token))
}

pub async fn me(state: web::Data<Ctx>, actor: AuthUser) -> AppResult<HttpResponse> {
    let user = state.auth.me(actor.id).await?;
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
    state: web::Data<Ctx>,
    actor: AuthUser,
    body: web::Json<ChangePasswordRequest>,
) -> AppResult<HttpResponse> {
    let req = body.into_inner().into_valid()?;
    let token = state.auth.change_password(actor.id, req).await?;
    Ok(response::ok("Password diperbarui", token))
}

/// Mencabut semua token milik user (semua perangkat).
pub async fn logout(state: web::Data<Ctx>, actor: AuthUser) -> AppResult<HttpResponse> {
    state.auth.revoke_tokens(actor.id).await?;
    Ok(response::no_content())
}
