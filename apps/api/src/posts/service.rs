use sqlx::PgPool;
use uuid::Uuid;

use rustrest::prelude::*;

use super::{domain::Post, dto::PostRequest, repo::PostRepository};

#[derive(Clone)]
pub struct PostService {
    posts: PostRepository,
}

impl PostService {
    pub fn new(pool: PgPool) -> Self {
        Self {
            posts: PostRepository::new(pool),
        }
    }

    pub async fn create(&self, actor: &AuthUser, req: PostRequest) -> AppResult<Post> {
        Ok(self.posts.create(actor.id, &req.title, &req.body).await?)
    }

    pub async fn get(&self, id: Uuid) -> AppResult<Post> {
        self.posts
            .find_by_id(id)
            .await?
            .ok_or_else(|| AppError::NotFound("Post tidak ditemukan".into()))
    }

    pub async fn list(
        &self,
        author_id: Option<Uuid>,
        page: &PageQuery,
    ) -> AppResult<(Vec<Post>, i64)> {
        Ok(self
            .posts
            .list(author_id, page.limit(), page.offset())
            .await?)
    }

    pub async fn update(&self, actor: &AuthUser, id: Uuid, req: PostRequest) -> AppResult<Post> {
        let post = self.get(id).await?;
        ensure_can_modify(actor, &post)?;
        self.posts
            .update(id, &req.title, &req.body)
            .await?
            .ok_or_else(|| AppError::NotFound("Post tidak ditemukan".into()))
    }

    pub async fn delete(&self, actor: &AuthUser, id: Uuid) -> AppResult<()> {
        let post = self.get(id).await?;
        ensure_can_modify(actor, &post)?;
        self.posts.delete(id).await?;
        Ok(())
    }
}

/// Aturan bisnis: pemilik boleh mengubah post-nya sendiri; selain itu butuh `posts.manage`.
fn ensure_can_modify(actor: &AuthUser, post: &Post) -> AppResult<()> {
    if actor.id == post.author_id || actor.can("posts.manage") {
        Ok(())
    } else {
        Err(AppError::Forbidden(
            "Anda tidak berhak mengubah post ini".into(),
        ))
    }
}
