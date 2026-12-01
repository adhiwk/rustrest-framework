use super::{User, UserRepository};
use crate::{error::AppResult, pagination::PageQuery};

#[derive(Clone)]
pub struct UserService {
    users: UserRepository,
}

impl UserService {
    pub fn new(users: UserRepository) -> Self {
        Self { users }
    }

    pub async fn list(&self, page: &PageQuery) -> AppResult<(Vec<User>, i64)> {
        Ok(self.users.list(page.limit(), page.offset()).await?)
    }
}
