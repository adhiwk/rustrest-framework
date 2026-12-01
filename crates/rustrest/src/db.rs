use std::{sync::LazyLock, time::Duration};

use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};

use crate::config::Config;

/// Connection pool dengan batas atas koneksi agar tidak membengkak saat lonjakan trafik.
pub async fn connect(config: &Config) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(config.db_max_connections)
        .min_connections(config.db_min_connections)
        .acquire_timeout(Duration::from_secs(config.db_acquire_timeout_secs))
        .idle_timeout(Duration::from_secs(600))
        .max_lifetime(Duration::from_secs(1800))
        .connect(&config.database_url)
        .await
}

/// Tabel catatan migration milik framework; migration aplikasi tetap di `_sqlx_migrations`.
pub const FRAMEWORK_MIGRATIONS_TABLE: &str = "_rustrest_migrations";

/// Migration framework (users, RBAC, files). Selalu dijalankan sebelum migration aplikasi
/// karena tabel aplikasi boleh punya foreign key ke `users`.
pub static FRAMEWORK_MIGRATIONS: LazyLock<Migrator> = LazyLock::new(|| {
    let mut m = sqlx::migrate!("./migrations");
    m.dangerous_set_table_name(FRAMEWORK_MIGRATIONS_TABLE);
    m
});

/// Terapkan migration framework lalu migration aplikasi.
pub async fn migrate(pool: &PgPool, app: &Migrator) -> Result<(), sqlx::migrate::MigrateError> {
    FRAMEWORK_MIGRATIONS.run(pool).await?;
    app.run(pool).await
}

/// Koneksi tunggal untuk perintah `migrate` (biasanya memakai user owner schema).
pub async fn connect_for_migration(url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(10))
        .connect(url)
        .await
}

/// Dipakai saat aplikasi tidak menjalankan migrasi sendiri: tolak start bila
/// skema database belum sesuai versi kode (mis. lupa menjalankan `migrate`).
pub async fn ensure_migrated(pool: &PgPool, app: &Migrator) -> Result<(), String> {
    let mut missing = pending(pool, &FRAMEWORK_MIGRATIONS, FRAMEWORK_MIGRATIONS_TABLE).await?;
    missing.extend(pending(pool, app, "_sqlx_migrations").await?);
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "ada migration yang belum diterapkan: {}; jalankan `backend-rust migrate`",
            missing.join(", ")
        ))
    }
}

async fn pending(pool: &PgPool, migrator: &Migrator, table: &str) -> Result<Vec<String>, String> {
    let ups = || {
        migrator
            .iter()
            .filter(|m| m.migration_type.is_up_migration())
    };
    if ups().next().is_none() {
        return Ok(Vec::new());
    }
    // Nama tabel konstanta internal, bukan input pengguna.
    let applied: Vec<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT version FROM {table} WHERE success"
    )))
    .fetch_all(pool)
    .await
    .map_err(|e| format!("tidak bisa membaca {table} ({e}); jalankan `backend-rust migrate`"))?;
    Ok(ups()
        .filter(|m| !applied.contains(&m.version))
        .map(|m| format!("{} {}", m.version, m.description))
        .collect())
}
