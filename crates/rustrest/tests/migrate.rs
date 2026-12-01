mod common;

use sqlx::migrate::Migrator;

static APP: Migrator = sqlx::migrate!("tests/fixtures/app_migrations");

#[tokio::test]
async fn framework_and_app_migrations_use_separate_tables() {
    let Some(db) = common::TestDb::new().await else {
        return;
    };

    rustrest::db::migrate(&db.pool, &APP).await.unwrap();
    rustrest::db::migrate(&db.pool, &APP).await.unwrap(); // idempoten

    let framework: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _rustrest_migrations")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let app: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(
        framework,
        rustrest::db::FRAMEWORK_MIGRATIONS
            .iter()
            .filter(|m| m.migration_type.is_up_migration())
            .count() as i64
    );
    assert_eq!(app, 1);
    assert_eq!(rustrest::db::ensure_migrated(&db.pool, &APP).await, Ok(()));

    db.drop().await;
}

#[tokio::test]
async fn ensure_migrated_reports_pending_app_migration() {
    let Some(db) = common::TestDb::new().await else {
        return;
    };
    let empty = Migrator::with_migrations(vec![]);
    rustrest::db::migrate(&db.pool, &empty).await.unwrap();

    let err = rustrest::db::ensure_migrated(&db.pool, &APP)
        .await
        .unwrap_err();
    assert!(err.contains("create widgets"), "{err}");

    db.drop().await;
}
