//! State bersama framework. Dipasang router sebagai `Extension<Ctx>`, jadi handler
//! cukup menulis `Extension(ctx): Extension<Ctx>`. Murah di-clone (satu `Arc`).
//! Aplikasi mendaftarkan state miliknya sendiri lewat [`crate::Server::state`].

use std::{ops::Deref, sync::Arc};

use sqlx::PgPool;

use crate::{
    auth::AuthService,
    config::Config,
    rbac::{RbacRepository, RbacService},
    storage::{FileService, Storage},
    users::{UserRepository, UserService},
};

#[derive(Clone)]
pub struct Ctx(Arc<CtxInner>);

pub struct CtxInner {
    pub pool: PgPool,
    pub config: Arc<Config>,
    pub auth: AuthService,
    pub rbac: RbacService,
    pub users: UserService,
    pub storage: Storage,
    pub files: FileService,
}

impl Deref for Ctx {
    type Target = CtxInner;

    fn deref(&self) -> &CtxInner {
        &self.0
    }
}

impl Ctx {
    pub fn new(pool: PgPool, config: Arc<Config>, storage: Storage) -> Self {
        let user_repo = UserRepository::new(pool.clone());
        Self(Arc::new(CtxInner {
            auth: AuthService::new(
                user_repo.clone(),
                &config.jwt_secret,
                config.jwt_ttl_minutes,
            ),
            rbac: RbacService::new(RbacRepository::new(pool.clone())),
            users: UserService::new(user_repo),
            files: FileService::new(pool.clone(), storage.clone()),
            storage,
            config,
            pool,
        }))
    }
}
