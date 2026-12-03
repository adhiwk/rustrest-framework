use axum::{Extension, http::StatusCode, response::Response};
use uuid::Uuid;

use super::{
    UserResponse,
    dto::{ResetPasswordRequest, SetStatusRequest},
};
use crate::{
    auth::{AuthUser, dto::RegisterRequest},
    ctx::Ctx,
    error::AppResult,
    http::{Json, Path, Query},
    pagination::PageQuery,
    response,
    validation::ValidatedRequest,
};

/// Dilindungi middleware `permission:users.view`.
pub async fn list(
    Extension(ctx): Extension<Ctx>,
    Query(page): Query<PageQuery>,
) -> AppResult<Response> {
    let page = page.into_valid()?;
    let (users, total) = ctx.users.list(&page).await?;
    let data: Vec<UserResponse> = users.into_iter().map(Into::into).collect();
    Ok(response::paginated("OK", data, page.meta(total)))
}

/// `POST /users` (`users.manage`): akun baru mendapat role default; role lain
/// diberikan lewat `PUT /users/{id}/roles` (`roles.manage`).
pub async fn create(
    Extension(ctx): Extension<Ctx>,
    Json(body): Json<RegisterRequest>,
) -> AppResult<Response> {
    let req = body.into_valid()?;
    let user = ctx.auth.register(req).await?;
    Ok(response::success(
        StatusCode::CREATED,
        "User dibuat",
        UserResponse::from(user),
    ))
}

pub async fn reset_password(
    Extension(ctx): Extension<Ctx>,
    actor: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<ResetPasswordRequest>,
) -> AppResult<Response> {
    let req = body.into_valid()?;
    let user = ctx.auth.reset_password(&actor, id, req.password).await?;
    Ok(response::ok(
        "Password user direset",
        UserResponse::from(user),
    ))
}

pub async fn set_status(
    Extension(ctx): Extension<Ctx>,
    actor: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<SetStatusRequest>,
) -> AppResult<Response> {
    let req = body.into_valid()?;
    let user = ctx.users.set_disabled(&actor, id, req.disabled).await?;
    Ok(response::ok(
        "Status user diperbarui",
        UserResponse::from(user),
    ))
}
