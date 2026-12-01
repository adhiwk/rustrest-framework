//! Entitas RBAC.

use chrono::{DateTime, Utc};

/// Role dengan bypass semua pengecekan permission (pola `Gate::before` Spatie).
pub const SUPER_ADMIN_ROLE: &str = "super-admin";
/// Role yang otomatis diberikan saat registrasi.
pub const DEFAULT_ROLE: &str = "user";

#[derive(Debug, Clone)]
pub struct Permission {
    pub id: i64,
    pub name: String,
    pub created_at: DateTime<Utc>,
}

/// Role beserta nama permission yang dimilikinya.
#[derive(Debug, Clone)]
pub struct Role {
    pub id: i64,
    pub name: String,
    pub permissions: Vec<String>,
    pub created_at: DateTime<Utc>,
}

/// Hak akses efektif seorang user: role + permission (langsung ∪ via role).
#[derive(Debug, Clone)]
pub struct UserAccess {
    pub roles: Vec<String>,
    pub direct_permissions: Vec<String>,
    pub permissions_via_roles: Vec<String>,
}
