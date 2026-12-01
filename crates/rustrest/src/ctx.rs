//! State bersama framework, didaftarkan sebagai `web::Data<Ctx>`.
//! Aplikasi mendaftarkan state miliknya sendiri secara terpisah.

use std::sync::Arc;

use sqlx::PgPool;

use crate::{
    auth::AuthService,
    config::Config,
    rbac::{RbacRepository, RbacService},
    storage::{FileService, Storage},
    users::{UserRepository, UserService},
};

#[derive(Clone)]
pub struct Ctx {
    pub pool: PgPool,
    pub config: Arc<Config>,
    pub auth: AuthService,
    pub rbac: RbacService,
    pub users: UserService,
    pub storage: Storage,
    pub files: FileService,
}

impl Ctx {
    pub fn new(pool: PgPool, config: Arc<Config>, storage: Storage) -> Self {
        let user_repo = UserRepository::new(pool.clone());
        Self {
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
        }
    }
}
