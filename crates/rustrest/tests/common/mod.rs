//! Utilitas test: database terisolasi per test (schema acak di `DATABASE_URL`).

#![allow(dead_code)]

use sqlx::{PgPool, postgres::PgPoolOptions};

pub struct TestDb {
    pub pool: PgPool,
    admin: PgPool,
    schema: String,
}

impl TestDb {
    /// `None` bila `DATABASE_URL` tidak diset (test DB dilewati).
    pub async fn new() -> Option<Self> {
        let _ = dotenvy::from_filename("../../.env.development");
        let Ok(url) = std::env::var("DATABASE_URL") else {
            eprintln!("DATABASE_URL tidak diset; test database dilewati");
            return None;
        };
        let schema = format!("rr_test_{}", uuid::Uuid::new_v4().simple());
        let admin = PgPoolOptions::new()
            .max_connections(1)
            .connect(&url)
            .await
            .unwrap();
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
            .execute(&admin)
            .await
            .unwrap();
        let path = schema.clone();
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .after_connect(move |conn, _| {
                let sql = format!("SET search_path TO {path}, public");
                Box::pin(async move {
                    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
                        .execute(conn)
                        .await?;
                    Ok(())
                })
            })
            .connect(&url)
            .await
            .unwrap();
        Some(Self {
            pool,
            admin,
            schema,
        })
    }

    pub async fn drop(self) {
        self.pool.close().await;
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "DROP SCHEMA {} CASCADE",
            self.schema
        )))
        .execute(&self.admin)
        .await
        .unwrap();
    }
}

/// Config dari `.env.development` (dimuat oleh `TestDb::new`).
pub fn config() -> std::sync::Arc<rustrest::config::Config> {
    std::sync::Arc::new(rustrest::config::Config::from_env().expect("config test"))
}
