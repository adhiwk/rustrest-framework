//! Middleware route RBAC, padanan middleware Spatie:
//!
//! | Spatie (Laravel)                         | Di sini                                   |
//! |------------------------------------------|-------------------------------------------|
//! | `->middleware('role:admin|editor')`      | `guard::role("admin|editor")`             |
//! | `->middleware('permission:a|b')`         | `guard::permission("a|b")`                |
//! | `->middleware('role_or_permission:x|y')` | `guard::role_or_permission("x|y")`        |
//!
//! Hasilnya sebuah layer axum: pasang per handler dengan
//! `get(handler.layer(guard::permission("posts.view")))` (perlu `axum::handler::Handler`),
//! atau untuk semua route sebuah router dengan `.route_layer(guard::permission(..))`.
//!
//! `|` berarti OR. `role` memakai `has_any_role` (tanpa bypass); `permission`
//! memakai `can_any` (super-admin lolos), sama seperti Spatie.
//! Belum login → 401, login tapi tidak berhak → 403.

use std::sync::Arc;

use axum::{
    extract::{FromRequestParts, Request, State},
    middleware::{FromFnLayer, Next, from_fn_with_state},
    response::{IntoResponse, Response},
};
use futures_util::future::BoxFuture;

use crate::auth::AuthUser;
use crate::error::AppError;

/// Aturan akses yang dicek [`Guard`].
pub enum Rule {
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

type GuardFn = fn(State<Arc<Rule>>, Request, Next) -> BoxFuture<'static, Response>;

/// Layer middleware RBAC (lihat dokumentasi modul).
pub type Guard = FromFnLayer<GuardFn, Arc<Rule>, (State<Arc<Rule>>, Request)>;

pub fn role(spec: &str) -> Guard {
    guard(Rule::Role(split(spec)))
}

pub fn permission(spec: &str) -> Guard {
    guard(Rule::Permission(split(spec)))
}

pub fn role_or_permission(spec: &str) -> Guard {
    guard(Rule::RoleOrPermission(split(spec)))
}

fn guard(rule: Rule) -> Guard {
    from_fn_with_state(Arc::new(rule), check as GuardFn)
}

fn check(State(rule): State<Arc<Rule>>, req: Request, next: Next) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        let (mut parts, body) = req.into_parts();
        // AuthUser di-cache di extensions; handler berikutnya tidak query ulang.
        let user = match AuthUser::from_request_parts(&mut parts, &()).await {
            Ok(user) => user,
            Err(e) => return e.into_response(),
        };
        if !rule.allows(&user) {
            return AppError::Forbidden("Anda tidak memiliki izin untuk aksi ini".into())
                .into_response();
        }
        next.run(Request::from_parts(parts, body)).await
    })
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
