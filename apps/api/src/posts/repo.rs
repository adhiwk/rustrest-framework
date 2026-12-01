use sqlx::PgPool;
use uuid::Uuid;

use rustrest::pagination::paginate;

use super::domain::Post;

#[derive(Clone)]
pub struct PostRepository {
    pool: PgPool,
}

impl PostRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn create(&self, author_id: Uuid, title: &str, body: &str) -> sqlx::Result<Post> {
        sqlx::query_as!(
            Post,
            "INSERT INTO posts (author_id, title, body) VALUES ($1, $2, $3)
             RETURNING id, author_id, title, body, created_at, updated_at",
            author_id,
            title,
            body
        )
        .fetch_one(&self.pool)
        .await
    }

    pub async fn find_by_id(&self, id: Uuid) -> sqlx::Result<Option<Post>> {
        sqlx::query_as!(
            Post,
            "SELECT id, author_id, title, body, created_at, updated_at FROM posts WHERE id = $1",
            id
        )
        .fetch_optional(&self.pool)
        .await
    }

    /// `author_id = None` → semua post.
    pub async fn list(
        &self,
        author_id: Option<Uuid>,
        limit: i64,
        offset: i64,
    ) -> sqlx::Result<(Vec<Post>, i64)> {
        paginate(
            sqlx::query_as!(
                Post,
                "SELECT id, author_id, title, body, created_at, updated_at FROM posts
                 WHERE ($1::uuid IS NULL OR author_id = $1)
                 ORDER BY created_at DESC LIMIT $2 OFFSET $3",
                author_id,
                limit,
                offset
            )
            .fetch_all(&self.pool),
            sqlx::query_scalar!(
                r#"SELECT COUNT(*) AS "count!" FROM posts WHERE ($1::uuid IS NULL OR author_id = $1)"#,
                author_id
            )
            .fetch_one(&self.pool),
        )
        .await
    }

    pub async fn update(&self, id: Uuid, title: &str, body: &str) -> sqlx::Result<Option<Post>> {
        sqlx::query_as!(
            Post,
            "UPDATE posts SET title = $2, body = $3, updated_at = now() WHERE id = $1
             RETURNING id, author_id, title, body, created_at, updated_at",
            id,
            title,
            body
        )
        .fetch_optional(&self.pool)
        .await
    }

    pub async fn delete(&self, id: Uuid) -> sqlx::Result<bool> {
        let res = sqlx::query!("DELETE FROM posts WHERE id = $1", id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }
}
