//! Manajemen role & permission (padanan Role::create, givePermissionTo/syncPermissions,
//! assignRole/syncRoles, getAllPermissions di Spatie).
//! Semua route di sini dilindungi middleware `permission:roles.manage`
//! (kecuali GET akses user: `users.view|roles.manage`).

use actix_web::{HttpResponse, http::StatusCode, web};
use uuid::Uuid;

use super::dto::{
    CreatePermissionRequest, CreateRoleRequest, PermissionResponse, RoleResponse,
    SyncPermissionsRequest, SyncRolesRequest, UserAccessResponse,
};
use crate::{auth::AuthUser, ctx::Ctx, error::AppResult, response, validation::ValidatedRequest};

pub async fn list_permissions(state: web::Data<Ctx>) -> AppResult<HttpResponse> {
    let data: Vec<PermissionResponse> = state
        .rbac
        .list_permissions()
        .await?
        .into_iter()
        .map(Into::into)
        .collect();
    Ok(response::ok("OK", data))
}

pub async fn create_permission(
    state: web::Data<Ctx>,
    body: web::Json<CreatePermissionRequest>,
) -> AppResult<HttpResponse> {
    let req = body.into_inner().into_valid()?;
    let p = state.rbac.create_permission(&req.name).await?;
    Ok(response::success(
        StatusCode::CREATED,
        "Permission dibuat",
        PermissionResponse::from(p),
    ))
}

pub async fn delete_permission(
    state: web::Data<Ctx>,
    id: web::Path<i64>,
) -> AppResult<HttpResponse> {
    state.rbac.delete_permission(id.into_inner()).await?;
    Ok(response::no_content())
}

pub async fn list_roles(state: web::Data<Ctx>) -> AppResult<HttpResponse> {
    let data: Vec<RoleResponse> = state
        .rbac
        .list_roles()
        .await?
        .into_iter()
        .map(Into::into)
        .collect();
    Ok(response::ok("OK", data))
}

pub async fn get_role(state: web::Data<Ctx>, id: web::Path<i64>) -> AppResult<HttpResponse> {
    let role = state.rbac.get_role(id.into_inner()).await?;
    Ok(response::ok("OK", RoleResponse::from(role)))
}

pub async fn create_role(
    state: web::Data<Ctx>,
    body: web::Json<CreateRoleRequest>,
) -> AppResult<HttpResponse> {
    let req = body.into_inner().into_valid()?;
    let role = state.rbac.create_role(req).await?;
    Ok(response::success(
        StatusCode::CREATED,
        "Role dibuat",
        RoleResponse::from(role),
    ))
}

pub async fn delete_role(state: web::Data<Ctx>, id: web::Path<i64>) -> AppResult<HttpResponse> {
    state.rbac.delete_role(id.into_inner()).await?;
    Ok(response::no_content())
}

pub async fn sync_role_permissions(
    state: web::Data<Ctx>,
    id: web::Path<i64>,
    body: web::Json<SyncPermissionsRequest>,
) -> AppResult<HttpResponse> {
    let req = body.into_inner().into_valid()?;
    let role = state
        .rbac
        .sync_role_permissions(id.into_inner(), req)
        .await?;
    Ok(response::ok(
        "Permission role diperbarui",
        RoleResponse::from(role),
    ))
}

pub async fn user_access(state: web::Data<Ctx>, id: web::Path<Uuid>) -> AppResult<HttpResponse> {
    let id = id.into_inner();
    let access = state.rbac.user_access(id).await?;
    Ok(response::ok("OK", UserAccessResponse::new(id, access)))
}

pub async fn sync_user_roles(
    state: web::Data<Ctx>,
    actor: AuthUser,
    id: web::Path<Uuid>,
    body: web::Json<SyncRolesRequest>,
) -> AppResult<HttpResponse> {
    let req = body.into_inner().into_valid()?;
    let id = id.into_inner();
    let access = state.rbac.sync_user_roles(&actor, id, req).await?;
    Ok(response::ok(
        "Role user diperbarui",
        UserAccessResponse::new(id, access),
    ))
}

pub async fn sync_user_permissions(
    state: web::Data<Ctx>,
    id: web::Path<Uuid>,
    body: web::Json<SyncPermissionsRequest>,
) -> AppResult<HttpResponse> {
    let req = body.into_inner().into_valid()?;
    let id = id.into_inner();
    let access = state.rbac.sync_user_permissions(id, req).await?;
    Ok(response::ok(
        "Permission langsung user diperbarui",
        UserAccessResponse::new(id, access),
    ))
}
