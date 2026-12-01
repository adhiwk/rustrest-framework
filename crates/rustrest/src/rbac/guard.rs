//! Middleware route RBAC, padanan middleware Spatie:
//!
//! | Spatie (Laravel)                         | Di sini                                              |
//! |------------------------------------------|------------------------------------------------------|
//! | `->middleware('role:admin|editor')`      | `.wrap(from_fn(rbac::role("admin|editor")))`         |
//! | `->middleware('permission:a|b')`         | `.wrap(from_fn(rbac::permission("a|b")))`            |
//! | `->middleware('role_or_permission:x|y')` | `.wrap(from_fn(rbac::role_or_permission("x|y")))`    |
//!
//! `|` berarti OR. `role` memakai `has_any_role` (tanpa bypass); `permission`
//! memakai `can_any` (super-admin lolos), sama seperti Spatie.
//! Belum login → 401, login tapi tidak berhak → 403.

use std::rc::Rc;

use actix_web::{
    Error,
    body::MessageBody,
    dev::{ServiceRequest, ServiceResponse},
    middleware::Next,
};
use futures_util::future::LocalBoxFuture;

use crate::auth::AuthUser;
use crate::error::AppError;

#[cfg_attr(not(test), allow(dead_code))]
enum Rule {
    Role(Vec<String>),
    Permission(Vec<String>),
    RoleOrPermission(Vec<String>),
}

impl Rule {
    fn allows(&self, user: &AuthUser) -> bool {
        match self {
            Rule::Role(roles) => user.has_any_role(roles),
            Rule::Permission(perms) => user.can_any(perms),
            Rule::RoleOrPermission(items) => user.has_any_role(items) || user.can_any(items),
        }
    }
}

type MwFuture<B> = LocalBoxFuture<'static, Result<ServiceResponse<B>, Error>>;

#[allow(dead_code)] // API middleware `role:` Spatie; belum dipakai route bawaan
pub fn role<B: MessageBody + 'static>(
    spec: &str,
) -> impl Fn(ServiceRequest, Next<B>) -> MwFuture<B> + 'static {
    guard(Rule::Role(split(spec)))
}

pub fn permission<B: MessageBody + 'static>(
    spec: &str,
) -> impl Fn(ServiceRequest, Next<B>) -> MwFuture<B> + 'static {
    guard(Rule::Permission(split(spec)))
}

#[allow(dead_code)] // API middleware `role_or_permission:` Spatie
pub fn role_or_permission<B: MessageBody + 'static>(
    spec: &str,
) -> impl Fn(ServiceRequest, Next<B>) -> MwFuture<B> + 'static {
    guard(Rule::RoleOrPermission(split(spec)))
}

fn guard<B: MessageBody + 'static>(
    rule: Rule,
) -> impl Fn(ServiceRequest, Next<B>) -> MwFuture<B> + 'static {
    let rule = Rc::new(rule);
    move |mut req: ServiceRequest, next: Next<B>| {
        let rule = rule.clone();
        Box::pin(async move {
            // AuthUser di-cache di extensions; handler berikutnya tidak query ulang.
            let user = req.extract::<AuthUser>().await?;
            if !rule.allows(&user) {
                return Err(
                    AppError::Forbidden("Anda tidak memiliki izin untuk aksi ini".into()).into(),
                );
            }
            next.call(req).await
        })
    }
}

fn split(spec: &str) -> Vec<String> {
    let items: Vec<String> = spec
        .split('|')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    assert!(!items.is_empty(), "spesifikasi RBAC kosong");
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(roles: &[&str], perms: &[&str]) -> AuthUser {
        AuthUser {
            id: uuid::Uuid::nil(),
            roles: roles.iter().map(|s| s.to_string()).collect(),
            permissions: perms.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn rules_follow_spatie_semantics() {
        let editor = user(&["editor"], &["posts.view"]);
        let sa = user(&["super-admin"], &[]);
        let role = Rule::Role(split("admin|editor"));
        let perm = Rule::Permission(split("posts.manage|posts.view"));
        let either = Rule::RoleOrPermission(split("admin|posts.view"));

        assert!(role.allows(&editor));
        assert!(perm.allows(&editor));
        assert!(either.allows(&editor));
        assert!(!Rule::Permission(split("posts.manage")).allows(&editor));
        // super-admin lolos cek permission (Gate::before), tapi tidak cek role.
        assert!(Rule::Permission(split("apa.saja")).allows(&sa));
        assert!(!role.allows(&sa));
    }

    #[test]
    fn splits_pipe_spec() {
        assert_eq!(split("admin | editor|"), vec!["admin", "editor"]);
    }
}
