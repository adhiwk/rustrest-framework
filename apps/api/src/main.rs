mod posts;

use sqlx::migrate::Migrator;

static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    rustrest::Server::from_env()
        .migrations(&MIGRATIONS)
        .state(|ctx| posts::PostService::new(ctx.pool.clone()))
        .routes(posts::routes)
        .run()
        .await
}
