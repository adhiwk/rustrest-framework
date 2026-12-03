//! Manajemen role & permission (padanan Role::create, givePermissionTo/syncPermissions,
//! assignRole/syncRoles, getAllPermissions di Spatie).
//! Semua route di sini dilindungi middleware `permission:roles.manage`
//! (kecuali GET akses user: `users.view|roles.manage`).

use axum::{Extension, http::StatusCode, response::Response};
use uuid::Uuid;

use super::dto::{
    CreatePermissionRequest, CreateRoleRequest, PermissionResponse, RoleResponse,
    SyncPermissionsRequest, SyncRolesRequest, UserAccessResponse,
};
use crate::{
    auth::AuthUser,
    ctx::Ctx,
    error::AppResult,
    http::{Json, Path},
    response,
    validation::ValidatedRequest,
};

pub async fn list_permissions(Extension(ctx): Extension<Ctx>) -> AppResult<Response> {
    let data: Vec<PermissionResponse> = ctx
        .rbac
        .list_permissions()
        .await?
        .into_iter()
        .map(Into::into)
        .collect();
    Ok(response::ok("OK", data))
}

pub async fn create_permission(
    Extension(ctx): Extension<Ctx>,
    Json(body): Json<CreatePermissionRequest>,
) -> AppResult<Response> {
    let req = body.into_valid()?;
    let p = ctx.rbac.create_permission(&req.name).await?;
    Ok(response::success(
        StatusCode::CREATED,
        "Permission dibuat",
        PermissionResponse::from(p),
    ))
}

pub async fn delete_permission(
    Extension(ctx): Extension<Ctx>,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    ctx.rbac.delete_permission(id).await?;
    Ok(response::no_content())
}

pub async fn list_roles(Extension(ctx): Extension<Ctx>) -> AppResult<Response> {
    let data: Vec<RoleResponse> = ctx
        .rbac
        .list_roles()
        .await?
        .into_iter()
        .map(Into::into)
        .collect();
    Ok(response::ok("OK", data))
}

pub async fn get_role(Extension(ctx): Extension<Ctx>, Path(id): Path<i64>) -> AppResult<Response> {
    let role = ctx.rbac.get_role(id).await?;
    Ok(response::ok("OK", RoleResponse::from(role)))
}

pub async fn create_role(
    Extension(ctx): Extension<Ctx>,
    Json(body): Json<CreateRoleRequest>,
) -> AppResult<Response> {
    let req = body.into_valid()?;
    let role = ctx.rbac.create_role(req).await?;
    Ok(response::success(
        StatusCode::CREATED,
        "Role dibuat",
        RoleResponse::from(role),
    ))
}

pub async fn delete_role(
    Extension(ctx): Extension<Ctx>,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    ctx.rbac.delete_role(id).await?;
    Ok(response::no_content())
}

pub async fn sync_role_permissions(
    Extension(ctx): Extension<Ctx>,
    Path(id): Path<i64>,
    Json(body): Json<SyncPermissionsRequest>,
) -> AppResult<Response> {
    let req = body.into_valid()?;
    let role = ctx.rbac.sync_role_permissions(id, req).await?;
    Ok(response::ok(
        "Permission role diperbarui",
        RoleResponse::from(role),
    ))
}

pub async fn user_access(
    Extension(ctx): Extension<Ctx>,
    Path(id): Path<Uuid>,
) -> AppResult<Response> {
    let access = ctx.rbac.user_access(id).await?;
    Ok(response::ok("OK", UserAccessResponse::new(id, access)))
}

pub async fn sync_user_roles(
    Extension(ctx): Extension<Ctx>,
    actor: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<SyncRolesRequest>,
) -> AppResult<Response> {
    let req = body.into_valid()?;
    let access = ctx.rbac.sync_user_roles(&actor, id, req).await?;
    Ok(response::ok(
        "Role user diperbarui",
        UserAccessResponse::new(id, access),
    ))
}

pub async fn sync_user_permissions(
    Extension(ctx): Extension<Ctx>,
    Path(id): Path<Uuid>,
    Json(body): Json<SyncPermissionsRequest>,
) -> AppResult<Response> {
    let req = body.into_valid()?;
    let access = ctx.rbac.sync_user_permissions(id, req).await?;
    Ok(response::ok(
        "Permission langsung user diperbarui",
        UserAccessResponse::new(id, access),
    ))
}
