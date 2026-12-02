use actix_web::{HttpResponse, http::StatusCode, web};
use uuid::Uuid;

use super::{
    UserResponse,
    dto::{ResetPasswordRequest, SetStatusRequest},
};
use crate::{
    auth::{AuthUser, dto::RegisterRequest},
    ctx::Ctx,
    error::AppResult,
    pagination::PageQuery,
    response,
    validation::ValidatedRequest,
};

/// Dilindungi middleware `permission:users.view`.
pub async fn list(state: web::Data<Ctx>, query: web::Query<PageQuery>) -> AppResult<HttpResponse> {
    let page = query.into_inner().into_valid()?;
    let (users, total) = state.users.list(&page).await?;
    let data: Vec<UserResponse> = users.into_iter().map(Into::into).collect();
    Ok(response::paginated("OK", data, page.meta(total)))
}

/// `POST /users` (`users.manage`): akun baru mendapat role default; role lain
/// diberikan lewat `PUT /users/{id}/roles` (`roles.manage`).
pub async fn create(
    state: web::Data<Ctx>,
    body: web::Json<RegisterRequest>,
) -> AppResult<HttpResponse> {
    let req = body.into_inner().into_valid()?;
    let user = state.auth.register(req).await?;
    Ok(response::success(
        StatusCode::CREATED,
        "User dibuat",
        UserResponse::from(user),
    ))
}

pub async fn reset_password(
    state: web::Data<Ctx>,
    actor: AuthUser,
    id: web::Path<Uuid>,
    body: web::Json<ResetPasswordRequest>,
) -> AppResult<HttpResponse> {
    let req = body.into_inner().into_valid()?;
    let user = state
        .auth
        .reset_password(&actor, id.into_inner(), req.password)
        .await?;
    Ok(response::ok(
        "Password user direset",
        UserResponse::from(user),
    ))
}

pub async fn set_status(
    state: web::Data<Ctx>,
    actor: AuthUser,
    id: web::Path<Uuid>,
    body: web::Json<SetStatusRequest>,
) -> AppResult<HttpResponse> {
    let req = body.into_inner().into_valid()?;
    let user = state
        .users
        .set_disabled(&actor, id.into_inner(), req.disabled)
        .await?;
    Ok(response::ok(
        "Status user diperbarui",
        UserResponse::from(user),
    ))
}
