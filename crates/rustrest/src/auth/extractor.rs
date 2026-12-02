//! Autentikasi `Authorization: Bearer <JWT>` + hak akses RBAC user.
//!
//! JWT hanya membawa `sub` dan `ver`; role, permission, dan `token_version` dimuat
//! dari database per request (satu query terindeks), jadi perubahan role/permission
//! dan pencabutan token (logout, ganti password) langsung berlaku.
//! Hasilnya di-cache di extensions request sehingga middleware RBAC dan handler
//! tidak memuat ulang.
//!
//! Semantik mengikuti spatie/laravel-permission:
//! - `has_permission_to` → permission langsung ∪ via role, TANPA bypass super-admin.
//! - `can` / `can_any` → seperti `Gate`: role `super-admin` selalu lolos.

use std::collections::HashSet;

use actix_web::{FromRequest, HttpMessage, HttpRequest, dev::Payload, http::header, web};
use futures_util::future::LocalBoxFuture;
use uuid::Uuid;

use crate::{
    ctx::Ctx,
    error::{AppError, AppResult},
    rbac::domain::SUPER_ADMIN_ROLE,
};

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: Uuid,
    pub roles: Vec<String>,
    /// Gabungan permission langsung dan permission via role.
    pub permissions: HashSet<String>,
}

impl AuthUser {
    pub fn has_role(&self, role: &str) -> bool {
        self.roles.iter().any(|r| r == role)
    }

    pub fn has_any_role<S: AsRef<str>>(&self, roles: &[S]) -> bool {
        roles.iter().any(|r| self.has_role(r.as_ref()))
    }

    pub fn has_all_roles<S: AsRef<str>>(&self, roles: &[S]) -> bool {
        roles.iter().all(|r| self.has_role(r.as_ref()))
    }

    pub fn is_super_admin(&self) -> bool {
        self.has_role(SUPER_ADMIN_ROLE)
    }

    pub fn has_permission_to(&self, permission: &str) -> bool {
        self.permissions.contains(permission)
    }

    pub fn can(&self, permission: &str) -> bool {
        self.is_super_admin() || self.has_permission_to(permission)
    }

    pub fn can_any<S: AsRef<str>>(&self, permissions: &[S]) -> bool {
        self.is_super_admin()
            || permissions
                .iter()
                .any(|p| self.has_permission_to(p.as_ref()))
    }
}

impl FromRequest for AuthUser {
    type Error = AppError;
    type Future = LocalBoxFuture<'static, Result<Self, Self::Error>>;

    fn from_request(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        if let Some(user) = req.extensions().get::<AuthUser>() {
            let user = user.clone();
            return Box::pin(async move { Ok(user) });
        }
        let req = req.clone();
        Box::pin(async move {
            let user = authenticate(&req).await?;
            req.extensions_mut().insert(user.clone());
            Ok(user)
        })
    }
}

async fn authenticate(req: &HttpRequest) -> AppResult<AuthUser> {
    let state = req
        .app_data::<web::Data<Ctx>>()
        .ok_or_else(|| AppError::Internal("Ctx tidak terdaftar".into()))?;
    let token = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Unauthorized("Token autentikasi diperlukan".into()))?;
    let claims = state.auth.verify_token(token.trim())?;
    let access = state
        .rbac
        .access(claims.sub)
        .await?
        .ok_or_else(|| AppError::Unauthorized("Akun tidak ditemukan".into()))?;
    if access.token_version != claims.ver {
        return Err(AppError::Unauthorized("Token sudah dicabut".into()));
    }
    if access.disabled {
        return Err(AppError::Unauthorized("Akun dinonaktifkan".into()));
    }
    Ok(AuthUser {
        id: claims.sub,
        roles: access.roles,
        permissions: access
            .direct_permissions
            .into_iter()
            .chain(access.permissions_via_roles)
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(roles: &[&str], perms: &[&str]) -> AuthUser {
        AuthUser {
            id: Uuid::nil(),
            roles: roles.iter().map(|s| s.to_string()).collect(),
            permissions: perms.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn role_checks() {
        let u = user(&["admin", "user"], &[]);
        assert!(u.has_role("admin"));
        assert!(u.has_any_role(&["editor", "admin"]));
        assert!(!u.has_all_roles(&["admin", "editor"]));
        assert!(u.has_all_roles(&["admin", "user"]));
    }

    #[test]
    fn permission_checks_and_super_admin_bypass() {
        let u = user(&["user"], &["posts.view"]);
        assert!(u.can("posts.view"));
        assert!(!u.can("posts.manage"));

        let sa = user(&[SUPER_ADMIN_ROLE], &[]);
        assert!(sa.can("anything"));
        assert!(sa.can_any(&["x", "y"]));
        // seperti Spatie: has_permission_to tidak di-bypass
        assert!(!sa.has_permission_to("anything"));
    }
}
