use actix_web::{HttpResponse, http::StatusCode, web};
use serde::Deserialize;
use uuid::Uuid;

use rustrest::{
    prelude::*,
    response::{self, PageMeta},
};

use super::{
    dto::{PostRequest, PostResponse},
    service::PostService,
};

#[derive(Deserialize)]
pub struct PostFilter {
    pub author_id: Option<Uuid>,
}

pub async fn list(
    posts: web::Data<PostService>,
    _user: AuthUser,
    page: web::Query<PageQuery>,
    filter: web::Query<PostFilter>,
) -> AppResult<HttpResponse> {
    let page = page.into_inner().into_valid()?;
    let (posts, total) = posts.list(filter.author_id, &page).await?;
    let data: Vec<PostResponse> = posts.into_iter().map(Into::into).collect();
    Ok(response::paginated(
        "OK",
        data,
        PageMeta {
            page: page.page,
            per_page: page.per_page,
            total,
        },
    ))
}

pub async fn get(
    posts: web::Data<PostService>,
    _user: AuthUser,
    id: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let post = posts.get(id.into_inner()).await?;
    Ok(response::ok("OK", PostResponse::from(post)))
}

pub async fn create(
    posts: web::Data<PostService>,
    user: AuthUser,
    body: web::Json<PostRequest>,
) -> AppResult<HttpResponse> {
    let req = body.into_inner().into_valid()?;
    let post = posts.create(&user, req).await?;
    Ok(response::success(
        StatusCode::CREATED,
        "Post dibuat",
        PostResponse::from(post),
    ))
}

pub async fn update(
    posts: web::Data<PostService>,
    user: AuthUser,
    id: web::Path<Uuid>,
    body: web::Json<PostRequest>,
) -> AppResult<HttpResponse> {
    let req = body.into_inner().into_valid()?;
    let post = posts.update(&user, id.into_inner(), req).await?;
    Ok(response::ok("Post diperbarui", PostResponse::from(post)))
}

pub async fn delete(
    posts: web::Data<PostService>,
    user: AuthUser,
    id: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    posts.delete(&user, id.into_inner()).await?;
    Ok(response::no_content())
}
