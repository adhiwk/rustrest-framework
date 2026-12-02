//! Data RBAC: roles, permissions, dan tabel pivotnya.
//!
//! Operasi `sync_*` mengganti seluruh isi pivot secara atomik (setara
//! `syncPermissions` / `syncRoles` di Spatie). Nama yang tidak dikenal
//! dikembalikan sebagai `Err(SyncError::Unknown)` tanpa mengubah apa pun.

use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::domain::{Permission, Role, UserAccess};

pub enum SyncError {
    NotFound,
    Unknown(Vec<String>),
    Db(sqlx::Error),
}

impl From<sqlx::Error> for SyncError {
    fn from(e: sqlx::Error) -> Self {
        Self::Db(e)
    }
}

#[derive(Clone)]
pub struct RbacRepository {
    pool: PgPool,
}

impl RbacRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Hak akses efektif user; `None` bila user sudah tidak ada.
    pub async fn user_access(&self, user_id: Uuid) -> sqlx::Result<Option<UserAccess>> {
        sqlx::query_as!(
            UserAccess,
            r#"SELECT u.token_version, u.disabled_at IS NOT NULL AS "disabled!",
                ARRAY(SELECT r.name FROM user_has_roles ur JOIN roles r ON r.id = ur.role_id
                      WHERE ur.user_id = u.id ORDER BY r.name) AS "roles!",
                ARRAY(SELECT p.name FROM user_has_permissions up JOIN permissions p ON p.id = up.permission_id
                      WHERE up.user_id = u.id ORDER BY p.name) AS "direct_permissions!",
                ARRAY(SELECT DISTINCT p.name FROM user_has_roles ur
                      JOIN role_has_permissions rp ON rp.role_id = ur.role_id
                      JOIN permissions p ON p.id = rp.permission_id
                      WHERE ur.user_id = u.id ORDER BY p.name) AS "permissions_via_roles!"
             FROM users u WHERE u.id = $1"#,
            user_id
        )
        .fetch_optional(&self.pool)
        .await
    }

    // ---- permissions ----

    pub async fn list_permissions(&self) -> sqlx::Result<Vec<Permission>> {
        sqlx::query_as!(
            Permission,
            "SELECT id, name, created_at FROM permissions ORDER BY name"
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn create_permission(&self, name: &str) -> sqlx::Result<Permission> {
        sqlx::query_as!(
            Permission,
            "INSERT INTO permissions (name) VALUES ($1) RETURNING id, name, created_at",
            name
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn permission_name(&self, id: i64) -> sqlx::Result<Option<String>> {
        sqlx::query_scalar!("SELECT name FROM permissions WHERE id = $1", id)
            .fetch_optional(&self.pool)
            .await
    }

    pub async fn delete_permission(&self, id: i64) -> sqlx::Result<bool> {
        let res = sqlx::query!("DELETE FROM permissions WHERE id = $1", id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    // ---- roles ----

    pub async fn list_roles(&self) -> sqlx::Result<Vec<Role>> {
        sqlx::query_as!(
            Role,
            r#"SELECT r.id, r.name, r.created_at,
                    ARRAY(SELECT p.name FROM role_has_permissions rp JOIN permissions p ON p.id = rp.permission_id
                          WHERE rp.role_id = r.id ORDER BY p.name) AS "permissions!"
             FROM roles r ORDER BY r.name"#
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn find_role(&self, id: i64) -> sqlx::Result<Option<Role>> {
        sqlx::query_as!(
            Role,
            r#"SELECT r.id, r.name, r.created_at,
                    ARRAY(SELECT p.name FROM role_has_permissions rp JOIN permissions p ON p.id = rp.permission_id
                          WHERE rp.role_id = r.id ORDER BY p.name) AS "permissions!"
             FROM roles r WHERE r.id = $1"#,
            id
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn create_role(&self, name: &str, permissions: &[String]) -> Result<i64, SyncError> {
        let mut tx = self.pool.begin().await?;
        let id = sqlx::query_scalar!("INSERT INTO roles (name) VALUES ($1) RETURNING id", name)
            .fetch_one(&mut *tx)
            .await?;
        let ids = resolve_ids(&mut tx, Kind::Permission, permissions).await?;
        sqlx::query!(
            "INSERT INTO role_has_permissions (role_id, permission_id) SELECT $1, unnest($2::bigint[])",
            id,
            &ids
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(id)
    }

    pub async fn delete_role(&self, id: i64) -> sqlx::Result<bool> {
        let res = sqlx::query!("DELETE FROM roles WHERE id = $1", id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn sync_role_permissions(
        &self,
        role_id: i64,
        permissions: &[String],
    ) -> Result<(), SyncError> {
        let mut tx = self.pool.begin().await?;
        // Kunci baris role agar sync paralel pada role yang sama berjalan berurutan.
        let locked = sqlx::query_scalar!("SELECT id FROM roles WHERE id = $1 FOR UPDATE", role_id)
            .fetch_optional(&mut *tx)
            .await?;
        if locked.is_none() {
            return Err(SyncError::NotFound);
        }
        let ids = resolve_ids(&mut tx, Kind::Permission, permissions).await?;
        sqlx::query!(
            "DELETE FROM role_has_permissions WHERE role_id = $1",
            role_id
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "INSERT INTO role_has_permissions (role_id, permission_id) SELECT $1, unnest($2::bigint[])",
            role_id,
            &ids
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!("UPDATE roles SET updated_at = now() WHERE id = $1", role_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    // ---- assignment ke user ----

    pub async fn sync_user_roles(&self, user_id: Uuid, roles: &[String]) -> Result<(), SyncError> {
        let mut tx = self.pool.begin().await?;
        lock_user(&mut tx, user_id).await?;
        let ids = resolve_ids(&mut tx, Kind::Role, roles).await?;
        sqlx::query!("DELETE FROM user_has_roles WHERE user_id = $1", user_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query!(
            "INSERT INTO user_has_roles (user_id, role_id) SELECT $1, unnest($2::bigint[])",
            user_id,
            &ids
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn sync_user_permissions(
        &self,
        user_id: Uuid,
        permissions: &[String],
    ) -> Result<(), SyncError> {
        let mut tx = self.pool.begin().await?;
        lock_user(&mut tx, user_id).await?;
        let ids = resolve_ids(&mut tx, Kind::Permission, permissions).await?;
        sqlx::query!(
            "DELETE FROM user_has_permissions WHERE user_id = $1",
            user_id
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "INSERT INTO user_has_permissions (user_id, permission_id) SELECT $1, unnest($2::bigint[])",
            user_id,
            &ids
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

async fn lock_user(tx: &mut Transaction<'_, Postgres>, user_id: Uuid) -> Result<(), SyncError> {
    let found = sqlx::query_scalar!("SELECT id FROM users WHERE id = $1 FOR UPDATE", user_id)
        .fetch_optional(&mut **tx)
        .await?;
    found.map(|_| ()).ok_or(SyncError::NotFound)
}

enum Kind {
    Role,
    Permission,
}

/// Ubah daftar nama → id; gagal bila ada nama yang tidak terdaftar.
async fn resolve_ids(
    tx: &mut Transaction<'_, Postgres>,
    kind: Kind,
    names: &[String],
) -> Result<Vec<i64>, SyncError> {
    let rows: Vec<(i64, String)> = match kind {
        Kind::Role => {
            sqlx::query!("SELECT id, name FROM roles WHERE name = ANY($1)", names)
                .map(|r| (r.id, r.name))
                .fetch_all(&mut **tx)
                .await?
        }
        Kind::Permission => {
            sqlx::query!(
                "SELECT id, name FROM permissions WHERE name = ANY($1)",
                names
            )
            .map(|r| (r.id, r.name))
            .fetch_all(&mut **tx)
            .await?
        }
    };
    let mut unknown: Vec<String> = names
        .iter()
        .filter(|n| !rows.iter().any(|(_, name)| name == *n))
        .cloned()
        .collect();
    if !unknown.is_empty() {
        unknown.sort();
        unknown.dedup();
        return Err(SyncError::Unknown(unknown));
    }
    Ok(rows.into_iter().map(|(id, _)| id).collect())
}
