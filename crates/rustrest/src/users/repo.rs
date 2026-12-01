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
             RETURNING id, email, name, password_hash, created_at, updated_at",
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

    /// Idempoten & aman untuk banyak instance yang start bersamaan: buat user bila
    /// belum ada (password user yang sudah ada TIDAK ditimpa), lalu pastikan
    /// user tersebut memegang `role`. Mengembalikan `true` bila user baru dibuat.
    pub async fn ensure_with_role(
        &self,
        email: &str,
        name: &str,
        password_hash: &str,
        role: &str,
    ) -> sqlx::Result<bool> {
        let mut tx = self.pool.begin().await?;
        let created = sqlx::query!(
            "INSERT INTO users (email, name, password_hash) VALUES ($1, $2, $3)
             ON CONFLICT (email) DO NOTHING",
            email,
            name,
            password_hash
        )
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 1;
        sqlx::query!(
            "INSERT INTO user_has_roles (user_id, role_id)
             SELECT u.id, r.id FROM users u, roles r WHERE u.email = $1 AND r.name = $2
             ON CONFLICT DO NOTHING",
            email,
            role
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(created)
    }

    pub async fn find_by_email(&self, email: &str) -> sqlx::Result<Option<User>> {
        sqlx::query_as!(
            User,
            "SELECT id, email, name, password_hash, created_at, updated_at FROM users WHERE email = $1",
            email
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn find_by_id(&self, id: Uuid) -> sqlx::Result<Option<User>> {
        sqlx::query_as!(
            User,
            "SELECT id, email, name, password_hash, created_at, updated_at FROM users WHERE id = $1",
            id
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn list(&self, limit: i64, offset: i64) -> sqlx::Result<(Vec<User>, i64)> {
        paginate(
            sqlx::query_as!(
                User,
                "SELECT id, email, name, password_hash, created_at, updated_at FROM users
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
