use uuid::Uuid;

use super::{
    domain::{DEFAULT_ROLE, FRAMEWORK_PERMISSIONS, Permission, Role, SUPER_ADMIN_ROLE, UserAccess},
    dto::{CreateRoleRequest, SyncPermissionsRequest, SyncRolesRequest},
    repo::{RbacRepository, SyncError},
};
use crate::{
    auth::AuthUser,
    error::{AppError, AppResult},
};

/// Role sistem yang tidak boleh dihapus.
const PROTECTED_ROLES: [&str; 2] = [SUPER_ADMIN_ROLE, DEFAULT_ROLE];

#[derive(Clone)]
pub struct RbacService {
    repo: RbacRepository,
}

impl RbacService {
    pub fn new(repo: RbacRepository) -> Self {
        Self { repo }
    }

    pub async fn access(&self, user_id: Uuid) -> AppResult<Option<UserAccess>> {
        Ok(self.repo.user_access(user_id).await?)
    }

    pub async fn user_access(&self, user_id: Uuid) -> AppResult<UserAccess> {
        self.access(user_id)
            .await?
            .ok_or_else(|| AppError::NotFound("User tidak ditemukan".into()))
    }

    // ---- permissions ----

    pub async fn list_permissions(&self) -> AppResult<Vec<Permission>> {
        Ok(self.repo.list_permissions().await?)
    }

    pub async fn create_permission(&self, name: &str) -> AppResult<Permission> {
        self.repo
            .create_permission(name)
            .await
            .map_err(|e| conflict_as(e, "Permission sudah ada"))
    }

    pub async fn delete_permission(&self, id: i64) -> AppResult<()> {
        let not_found = || AppError::NotFound("Permission tidak ditemukan".into());
        let name = self.repo.permission_name(id).await?.ok_or_else(not_found)?;
        if FRAMEWORK_PERMISSIONS.contains(&name.as_str()) {
            return Err(AppError::Forbidden(format!(
                "Permission '{name}' dipakai framework dan tidak boleh dihapus"
            )));
        }
        if self.repo.delete_permission(id).await? {
            Ok(())
        } else {
            Err(not_found())
        }
    }

    // ---- roles ----

    pub async fn list_roles(&self) -> AppResult<Vec<Role>> {
        Ok(self.repo.list_roles().await?)
    }

    pub async fn get_role(&self, id: i64) -> AppResult<Role> {
        self.repo
            .find_role(id)
            .await?
            .ok_or_else(|| AppError::NotFound("Role tidak ditemukan".into()))
    }

    pub async fn create_role(&self, req: CreateRoleRequest) -> AppResult<Role> {
        let id = self
            .repo
            .create_role(&req.name, &req.permissions)
            .await
            .map_err(|e| sync_error(e, "permissions", "Role tidak ditemukan"))
            .map_err(|e| match e {
                AppError::Conflict(_) => AppError::Conflict("Role sudah ada".into()),
                other => other,
            })?;
        self.get_role(id).await
    }

    pub async fn delete_role(&self, id: i64) -> AppResult<()> {
        let role = self.get_role(id).await?;
        if PROTECTED_ROLES.contains(&role.name.as_str()) {
            return Err(AppError::Forbidden(format!(
                "Role '{}' adalah role sistem dan tidak boleh dihapus",
                role.name
            )));
        }
        self.repo.delete_role(id).await?;
        Ok(())
    }

    pub async fn sync_role_permissions(
        &self,
        id: i64,
        req: SyncPermissionsRequest,
    ) -> AppResult<Role> {
        self.repo
            .sync_role_permissions(id, &req.permissions)
            .await
            .map_err(|e| sync_error(e, "permissions", "Role tidak ditemukan"))?;
        self.get_role(id).await
    }

    // ---- assignment ke user ----

    /// Setara `$user->syncRoles([...])`, dengan aturan anti eskalasi:
    /// hanya super-admin yang boleh memberi/mencabut role super-admin,
    /// dan super-admin tidak bisa mencabut role super-admin dari dirinya sendiri.
    pub async fn sync_user_roles(
        &self,
        actor: &AuthUser,
        user_id: Uuid,
        req: SyncRolesRequest,
    ) -> AppResult<UserAccess> {
        let current = self.user_access(user_id).await?;
        let had = current.roles.iter().any(|r| r == SUPER_ADMIN_ROLE);
        let will = req.roles.iter().any(|r| r == SUPER_ADMIN_ROLE);
        if had != will && !actor.is_super_admin() {
            return Err(AppError::Forbidden(
                "Hanya super-admin yang boleh mengubah role super-admin".into(),
            ));
        }
        if had && !will && actor.id == user_id {
            return Err(AppError::Forbidden(
                "Tidak boleh mencabut role super-admin dari akun sendiri".into(),
            ));
        }
        self.repo
            .sync_user_roles(user_id, &req.roles)
            .await
            .map_err(|e| sync_error(e, "roles", "User tidak ditemukan"))?;
        self.user_access(user_id).await
    }

    /// Setara `$user->syncPermissions([...])` (permission langsung).
    pub async fn sync_user_permissions(
        &self,
        user_id: Uuid,
        req: SyncPermissionsRequest,
    ) -> AppResult<UserAccess> {
        self.repo
            .sync_user_permissions(user_id, &req.permissions)
            .await
            .map_err(|e| sync_error(e, "permissions", "User tidak ditemukan"))?;
        self.user_access(user_id).await
    }
}

fn conflict_as(e: sqlx::Error, msg: &str) -> AppError {
    match AppError::from(e) {
        AppError::Conflict(_) => AppError::Conflict(msg.into()),
        other => other,
    }
}

fn sync_error(e: SyncError, field: &str, not_found: &str) -> AppError {
    match e {
        SyncError::NotFound => AppError::NotFound(not_found.into()),
        SyncError::Unknown(names) => AppError::Validation(
            [(
                field.to_string(),
                vec![format!("tidak terdaftar: {}", names.join(", "))],
            )]
            .into(),
        ),
        SyncError::Db(e) => e.into(),
    }
}
