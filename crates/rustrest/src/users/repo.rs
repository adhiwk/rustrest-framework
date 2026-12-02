use sqlx::PgPool;
use uuid::Uuid;

use super::User;
use crate::pagination::paginate;

#[derive(Clone)]
pub struct UserRepository {
    pool: PgPool,
}

impl UserRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Membuat user sekaligus memberi role awal dalam satu transaksi.
    pub async fn create_with_role(
        &self,
        email: &str,
        name: &str,
        password_hash: &str,
        role: &str,
    ) -> sqlx::Result<User> {
        let mut tx = self.pool.begin().await?;
        let user = sqlx::query_as!(
            User,
            "INSERT INTO users (email, name, password_hash) VALUES ($1, $2, $3)
             RETURNING id, email, name, password_hash, token_version, disabled_at, created_at, updated_at",
            email,
            name,
            password_hash
        )
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query!(
            "INSERT INTO user_has_roles (user_id, role_id) SELECT $1, id FROM roles WHERE name = $2",
            user.id,
            role
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(user)
    }

    pub async fn find_by_email(&self, email: &str) -> sqlx::Result<Option<User>> {
        sqlx::query_as!(
            User,
            "SELECT id, email, name, password_hash, token_version, disabled_at, created_at, updated_at FROM users WHERE email = $1",
            email
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn find_by_id(&self, id: Uuid) -> sqlx::Result<Option<User>> {
        sqlx::query_as!(
            User,
            "SELECT id, email, name, password_hash, token_version, disabled_at, created_at, updated_at FROM users WHERE id = $1",
            id
        )
        .fetch_optional(&self.pool)
        .await
    }

    /// Ganti password dan cabut semua token lama (naikkan `token_version`).
    pub async fn update_password(&self, id: Uuid, password_hash: &str) -> sqlx::Result<User> {
        sqlx::query_as!(
            User,
            "UPDATE users SET password_hash = $2, token_version = token_version + 1, updated_at = now()
             WHERE id = $1
             RETURNING id, email, name, password_hash, token_version, disabled_at, created_at, updated_at",
            id,
            password_hash
        )
        .fetch_one(&self.pool)
        .await
    }

    /// Nonaktifkan (`true`) atau aktifkan kembali user. Menonaktifkan juga mencabut
    /// semua tokennya, sehingga mengaktifkan kembali tidak menghidupkan token lama.
    pub async fn set_disabled(&self, id: Uuid, disabled: bool) -> sqlx::Result<User> {
        sqlx::query_as!(
            User,
            "UPDATE users SET
                disabled_at = CASE WHEN $2 THEN COALESCE(disabled_at, now()) END,
                token_version = token_version + CASE WHEN $2 THEN 1 ELSE 0 END,
                updated_at = now()
             WHERE id = $1
             RETURNING id, email, name, password_hash, token_version, disabled_at, created_at, updated_at",
            id,
            disabled
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn has_role(&self, id: Uuid, role: &str) -> sqlx::Result<bool> {
        sqlx::query_scalar!(
            r#"SELECT EXISTS (
                 SELECT 1 FROM user_has_roles ur JOIN roles r ON r.id = ur.role_id
                  WHERE ur.user_id = $1 AND r.name = $2
               ) AS "exists!""#,
            id,
            role
        )
        .fetch_one(&self.pool)
        .await
    }

    /// Cabut semua token user (logout dari semua perangkat).
    pub async fn revoke_tokens(&self, id: Uuid) -> sqlx::Result<()> {
        sqlx::query!(
            "UPDATE users SET token_version = token_version + 1 WHERE id = $1",
            id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list(&self, limit: i64, offset: i64) -> sqlx::Result<(Vec<User>, i64)> {
        paginate(
            sqlx::query_as!(
                User,
                "SELECT id, email, name, password_hash, token_version, disabled_at, created_at, updated_at FROM users
                 ORDER BY created_at DESC LIMIT $1 OFFSET $2",
                limit,
                offset
            )
            .fetch_all(&self.pool),
            sqlx::query_scalar!(r#"SELECT COUNT(*) AS "count!" FROM users"#).fetch_one(&self.pool),
        )
        .await
    }
}
