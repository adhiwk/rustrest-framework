use actix_web::{HttpResponse, web};

use super::UserResponse;
use crate::{
    ctx::Ctx,
    error::AppResult,
    pagination::PageQuery,
    response::{self, PageMeta},
    validation::ValidatedRequest,
};

/// Dilindungi middleware `permission:users.view`.
pub async fn list(state: web::Data<Ctx>, query: web::Query<PageQuery>) -> AppResult<HttpResponse> {
    let page = query.into_inner().into_valid()?;
    let (users, total) = state.users.list(&page).await?;
    let data: Vec<UserResponse> = users.into_iter().map(Into::into).collect();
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
