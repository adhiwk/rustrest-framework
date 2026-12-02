use uuid::Uuid;

use super::{User, UserRepository};
use crate::{
    auth::AuthUser,
    error::{AppError, AppResult},
    pagination::PageQuery,
    rbac::domain::SUPER_ADMIN_ROLE,
};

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

    /// Nonaktifkan/aktifkan user lain. Akun sendiri tidak bisa dinonaktifkan
    /// (mencegah admin terakhir mengunci dirinya sendiri).
    pub async fn set_disabled(
        &self,
        actor: &AuthUser,
        user_id: Uuid,
        disabled: bool,
    ) -> AppResult<User> {
        if disabled && actor.id == user_id {
            return Err(AppError::Forbidden(
                "Tidak boleh menonaktifkan akun sendiri".into(),
            ));
        }
        manageable_target(&self.users, actor, user_id).await?;
        Ok(self.users.set_disabled(user_id, disabled).await?)
    }
}

/// User yang boleh dikelola `actor` (reset password, nonaktifkan). Anti eskalasi:
/// akun super-admin hanya boleh dikelola super-admin, sama seperti aturan role.
pub(crate) async fn manageable_target(
    users: &UserRepository,
    actor: &AuthUser,
    user_id: Uuid,
) -> AppResult<User> {
    let user = users
        .find_by_id(user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("User tidak ditemukan".into()))?;
    if !actor.is_super_admin() && users.has_role(user_id, SUPER_ADMIN_ROLE).await? {
        return Err(AppError::Forbidden(
            "Hanya super-admin yang boleh mengelola akun super-admin".into(),
        ));
    }
    Ok(user)
}
