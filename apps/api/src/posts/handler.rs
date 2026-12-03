use axum::{Extension, http::StatusCode, response::Response};
use serde::Deserialize;
use uuid::Uuid;

use rustrest::{prelude::*, response};

use super::{
    dto::{PostRequest, PostResponse},
    service::PostService,
};

#[derive(Deserialize)]
pub struct PostFilter {
    pub author_id: Option<Uuid>,
}

pub async fn list(
    Extension(posts): Extension<PostService>,
    Query(page): Query<PageQuery>,
    Query(filter): Query<PostFilter>,
) -> AppResult<Response> {
    let page = page.into_valid()?;
    let (posts, total) = posts.list(filter.author_id, &page).await?;
    let data: Vec<PostResponse> = posts.into_iter().map(Into::into).collect();
    Ok(response::paginated("OK", data, page.meta(total)))
}

pub async fn get(
    Extension(posts): Extension<PostService>,
    Path(id): Path<Uuid>,
) -> AppResult<Response> {
    let post = posts.get(id).await?;
    Ok(response::ok("OK", PostResponse::from(post)))
}

pub async fn create(
    Extension(posts): Extension<PostService>,
    user: AuthUser,
    Json(body): Json<PostRequest>,
) -> AppResult<Response> {
    let post = posts.create(&user, body.into_valid()?).await?;
    Ok(response::success(
        StatusCode::CREATED,
        "Post dibuat",
        PostResponse::from(post),
    ))
}

pub async fn update(
    Extension(posts): Extension<PostService>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<PostRequest>,
) -> AppResult<Response> {
    let post = posts.update(&user, id, body.into_valid()?).await?;
    Ok(response::ok("Post diperbarui", PostResponse::from(post)))
}

pub async fn delete(
    Extension(posts): Extension<PostService>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Response> {
    posts.delete(&user, id).await?;
    Ok(response::no_content())
}
