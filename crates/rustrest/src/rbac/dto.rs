use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::{Validate, ValidationError};

use super::domain::{Permission, Role, UserAccess};
use crate::validation::ValidatedRequest;

const MAX_NAMES: usize = 200;

/// Nama role/permission: 1-100 karakter `a-z 0-9 . _ -` dan spasi
/// (Spatie mengizinkan nama seperti "edit articles").
fn rbac_name(value: &str) -> Result<(), ValidationError> {
    let ok = !value.is_empty()
        && value.len() <= 100
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._- ".contains(c));
    if ok {
        Ok(())
    } else {
        let mut e = ValidationError::new("rbac_name");
        e.message = Some("1-100 karakter: huruf kecil, angka, spasi, '.', '_', '-'".into());
        Err(e)
    }
}

fn rbac_names(values: &[String]) -> Result<(), ValidationError> {
    if values.len() > MAX_NAMES {
        let mut e = ValidationError::new("too_many");
        e.message = Some(format!("maksimal {MAX_NAMES} item").into());
        return Err(e);
    }
    values.iter().try_for_each(|v| rbac_name(v))
}

fn normalize_name(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn normalize_names(v: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = v.iter().map(|s| normalize_name(s)).collect();
    out.sort();
    out.dedup();
    out
}

#[derive(Debug, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct CreatePermissionRequest {
    #[validate(custom(function = "rbac_name"))]
    pub name: String,
}

impl ValidatedRequest for CreatePermissionRequest {
    fn normalize(mut self) -> Self {
        self.name = normalize_name(&self.name);
        self
    }
}

#[derive(Debug, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct CreateRoleRequest {
    #[validate(custom(function = "rbac_name"))]
    pub name: String,
    #[serde(default)]
    #[validate(custom(function = "rbac_names"))]
    pub permissions: Vec<String>,
}

impl ValidatedRequest for CreateRoleRequest {
    fn normalize(mut self) -> Self {
        self.name = normalize_name(&self.name);
        self.permissions = normalize_names(self.permissions);
        self
    }
}

/// Setara `syncPermissions([...])`: daftar ini menggantikan seluruh isi lama.
#[derive(Debug, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct SyncPermissionsRequest {
    #[validate(custom(function = "rbac_names"))]
    pub permissions: Vec<String>,
}

impl ValidatedRequest for SyncPermissionsRequest {
    fn normalize(mut self) -> Self {
        self.permissions = normalize_names(self.permissions);
        self
    }
}

/// Setara `syncRoles([...])`.
#[derive(Debug, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct SyncRolesRequest {
    #[validate(custom(function = "rbac_names"))]
    pub roles: Vec<String>,
}

impl ValidatedRequest for SyncRolesRequest {
    fn normalize(mut self) -> Self {
        self.roles = normalize_names(self.roles);
        self
    }
}

#[derive(Debug, Serialize)]
pub struct PermissionResponse {
    pub id: i64,
    pub name: String,
    pub created_at: DateTime<Utc>,
}

impl From<Permission> for PermissionResponse {
    fn from(p: Permission) -> Self {
        Self {
            id: p.id,
            name: p.name,
            created_at: p.created_at,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct RoleResponse {
    pub id: i64,
    pub name: String,
    pub permissions: Vec<String>,
    pub created_at: DateTime<Utc>,
}

impl From<Role> for RoleResponse {
    fn from(r: Role) -> Self {
        Self {
            id: r.id,
            name: r.name,
            permissions: r.permissions,
            created_at: r.created_at,
        }
    }
}

/// Setara getRoleNames / getDirectPermissions / getPermissionsViaRoles / getAllPermissions.
#[derive(Debug, Serialize)]
pub struct UserAccessResponse {
    pub user_id: Uuid,
    pub roles: Vec<String>,
    pub direct_permissions: Vec<String>,
    pub permissions_via_roles: Vec<String>,
    pub all_permissions: Vec<String>,
}

impl UserAccessResponse {
    pub fn new(user_id: Uuid, a: UserAccess) -> Self {
        let mut all: Vec<String> = a
            .direct_permissions
            .iter()
            .chain(&a.permissions_via_roles)
            .cloned()
            .collect();
        all.sort();
        all.dedup();
        Self {
            user_id,
            roles: a.roles,
            direct_permissions: a.direct_permissions,
            permissions_via_roles: a.permissions_via_roles,
            all_permissions: all,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_validates_names() {
        let r = SyncRolesRequest {
            roles: vec!["  Admin ".into(), "admin".into(), "Edit   Articles".into()],
        }
        .into_valid()
        .unwrap();
        assert_eq!(r.roles, vec!["admin", "edit articles"]);

        let bad = CreatePermissionRequest {
            name: "posts;drop".into(),
        }
        .into_valid();
        assert!(bad.is_err());
    }
}
