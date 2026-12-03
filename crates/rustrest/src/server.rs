//! Perakitan aplikasi: subcommand `serve|migrate`, config, tracing, migration,
//! seeding super-admin, middleware (urutan tetap), route bawaan + route aplikasi.
//!
//! ```ignore
//! rustrest::Server::from_env()
//!     .migrations(&MIGRATIONS)
//!     .state(|ctx| PostService::new(ctx.pool.clone()))
//!     .routes(posts::routes())
//!     .run()
//!     .await
//! ```

use std::{net::SocketAddr, sync::Arc, time::Duration};

use axum::{
    Extension, Router,
    extract::DefaultBodyLimit,
    http::{Method, header},
    middleware::{from_fn, from_fn_with_state},
    routing::get,
};
use sqlx::migrate::Migrator;
use tokio::{net::TcpListener, sync::Notify};
use tower_http::cors::{AllowOrigin, CorsLayer};
use tracing_subscriber::{EnvFilter, fmt};

use crate::{
    auth,
    config::{self, AppEnv, Config},
    ctx::Ctx,
    db,
    error::AppError,
    health,
    http::{
        extractors::MAX_JSON_BYTES,
        rate_limit::{self, Limiter},
        request_id,
        security::security_headers,
    },
    rbac,
    storage::{self, Storage},
    users, welcome,
};

static NO_MIGRATIONS: Migrator = Migrator::DEFAULT;

/// Batas waktu menyelesaikan request yang sedang berjalan setelah sinyal berhenti.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(30);

/// Kelompok route bawaan yang bisa dimatikan dengan [`Server::without`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Builtin {
    /// `/api/v1/auth/*`
    Auth,
    /// `/api/v1/roles`, `/api/v1/permissions`
    Rbac,
    /// `/api/v1/users` (+ akses per user)
    Users,
    /// `/api/v1/files`, `/storage/public/*`
    Files,
    /// Halaman sambutan rustrest di `GET /`
    Welcome,
}

type StateFn = Box<dyn FnOnce(&Ctx, Router) -> Router + Send>;

pub struct Server {
    migrations: &'static Migrator,
    states: Vec<StateFn>,
    routes: Vec<Router>,
    disabled: Vec<Builtin>,
}

impl Default for Server {
    fn default() -> Self {
        Self::new()
    }
}

impl Server {
    pub fn new() -> Self {
        Self {
            migrations: &NO_MIGRATIONS,
            states: Vec::new(),
            routes: Vec::new(),
            disabled: Vec::new(),
        }
    }

    /// Sama dengan [`Server::new`]; config dibaca dari environment saat [`Server::run`].
    pub fn from_env() -> Self {
        Self::new()
    }

    /// Migration aplikasi (`sqlx::migrate!()`), dijalankan setelah migration framework.
    pub fn migrations(mut self, m: &'static Migrator) -> Self {
        self.migrations = m;
        self
    }

    /// State aplikasi, dibuat sekali dari `Ctx` lalu tersedia di handler sebagai
    /// `Extension<T>`. `T` di-clone per request, jadi simpan handle murah
    /// (mis. `PgPool`) atau bungkus dengan `Arc`.
    pub fn state<T: Clone + Send + Sync + 'static>(
        mut self,
        f: impl FnOnce(&Ctx) -> T + Send + 'static,
    ) -> Self {
        self.states
            .push(Box::new(move |ctx, router| router.layer(Extension(f(ctx)))));
        self
    }

    /// Route aplikasi, dipasang di bawah `/api/v1`.
    pub fn routes(mut self, routes: Router) -> Self {
        self.routes.push(routes);
        self
    }

    pub fn without(mut self, b: Builtin) -> Self {
        self.disabled.push(b);
        self
    }

    fn enabled(&self, b: Builtin) -> bool {
        !self.disabled.contains(&b)
    }

    /// Router lengkap: route bawaan + aplikasi, state, rate limit, CORS, header
    /// keamanan, request ID. Dipakai [`Server::run`]; di test panggil langsung dan
    /// pasang `MockConnectInfo` (rate limit butuh IP klien).
    pub fn router(mut self, ctx: Ctx) -> Router {
        let config = &ctx.config;
        let proxies = &config.trusted_proxies;
        let global_limiter = Limiter::per_second(
            proxies,
            config.rate_limit_per_second,
            config.rate_limit_burst,
        );

        let mut api = Router::new();
        if self.enabled(Builtin::Auth) {
            let limiter = Limiter::per_minute(
                proxies,
                config.auth_rate_limit_per_minute,
                config.auth_rate_limit_burst,
            );
            api = api.merge(auth::routes(&limiter, config.auth_registration));
        }
        if self.enabled(Builtin::Users) {
            api = api.merge(users::routes());
        }
        if self.enabled(Builtin::Rbac) {
            api = api.merge(rbac::routes());
        }
        if self.enabled(Builtin::Files) {
            let limiter = Limiter::per_minute(
                proxies,
                config.upload_rate_limit_per_minute,
                config.upload_rate_limit_burst,
            );
            api = api.merge(storage::routes(&limiter, ctx.storage.max_bytes()));
        }
        for routes in std::mem::take(&mut self.routes) {
            api = api.merge(routes);
        }

        let mut limited = Router::new().route("/health", get(health::health));
        if self.enabled(Builtin::Welcome) {
            limited = limited.merge(welcome::routes());
        }
        let limited = limited.nest("/api/v1", api);
        let limited = limited
            .fallback(not_found)
            .method_not_allowed_fallback(method_not_allowed)
            .layer(from_fn_with_state(global_limiter, rate_limit::enforce));

        // File publik (untuk <img src>) di luar rate limit global: satu halaman bisa
        // memuat puluhan gambar sekaligus. Path divalidasi ketat sebelum menyentuh disk.
        let mut app = limited;
        if self.enabled(Builtin::Files) && ctx.storage.driver() != "s3" {
            app = app.merge(storage::public_routes());
        }
        for state in self.states {
            app = state(&ctx, app);
        }

        // Urutan layer: yang terakhir dipasang = paling luar.
        let app = app
            .layer(DefaultBodyLimit::max(MAX_JSON_BYTES))
            .layer(cors(&ctx.config.cors_allowed_origins))
            .layer(Extension(ctx));
        security_headers(app).layer(from_fn(request_id::request_id))
    }

    pub async fn run(self) -> std::io::Result<()> {
        match std::env::args().nth(1).as_deref() {
            None | Some("serve") => self.serve().await,
            Some("migrate") => migrate_command(self.migrations).await,
            Some(other) => {
                eprintln!("perintah tidak dikenal: {other}\npemakaian: <binary> [serve|migrate]");
                std::process::exit(2);
            }
        }
    }

    async fn serve(self) -> std::io::Result<()> {
        let config = Config::from_env().unwrap_or_else(|e| {
            eprintln!("konfigurasi tidak valid: {e}");
            std::process::exit(1);
        });
        init_tracing(config.json_logs);

        let pool = db::connect(&config)
            .await
            .unwrap_or_else(|e| fatal(format!("gagal konek ke database: {e}")));
        if config.run_migrations {
            db::migrate(&pool, self.migrations)
                .await
                .unwrap_or_else(|e| fatal(format!("migration gagal: {e}")));
            tracing::info!("migration selesai");
        } else if let Err(e) = db::ensure_migrated(&pool, self.migrations).await {
            fatal(format!("skema database belum siap: {e}"));
        }

        let config = Arc::new(config);
        let storage = Storage::from_config(&config.storage)
            .unwrap_or_else(|e| fatal(format!("storage tidak valid: {e}")));
        tracing::info!(driver = storage.driver(), "storage siap");
        let ctx = Ctx::new(pool, config.clone(), storage);
        if let Some(seed) = &config.superadmin {
            match ctx.auth.ensure_superadmin(seed).await {
                Ok(true) => tracing::info!(email = %seed.email, "akun super-admin bawaan dibuat"),
                Ok(false) => tracing::info!(
                    email = %seed.email,
                    "SUPERADMIN_EMAIL sudah terdaftar; akun tidak diubah (role super-admin hanya diberikan saat akun dibuat)"
                ),
                Err(e) => fatal(format!("gagal menyiapkan akun super-admin bawaan: {e}")),
            }
        }

        let app = self.router(ctx);
        let listener = TcpListener::bind((config.host.as_str(), config.port)).await?;
        tracing::info!(
            env = ?config.app_env,
            "server berjalan di {}",
            browsable_url(listener.local_addr()?)
        );

        let stopping = Arc::new(Notify::new());
        let server = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(shutdown_signal(stopping.clone()));
        tokio::select! {
            res = server => res,
            () = async {
                stopping.notified().await;
                tokio::time::sleep(SHUTDOWN_GRACE).await;
            } => {
                tracing::warn!("request belum selesai setelah {SHUTDOWN_GRACE:?}; server dihentikan paksa");
                Ok(())
            }
        }
    }
}

/// Selesai saat Ctrl+C / SIGTERM diterima; `stopping` memulai hitungan mundur paksa.
async fn shutdown_signal(stopping: Arc<Notify>) {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("gagal memasang handler Ctrl+C");
    };
    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("gagal memasang handler SIGTERM")
            .recv()
            .await;
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("sinyal berhenti diterima; menyelesaikan request yang berjalan");
    stopping.notify_one();
}

/// URL yang bisa langsung diklik untuk alamat yang di-bind. Alamat wildcard
/// (`0.0.0.0` / `::`) tidak bisa dibuka di browser, jadi diganti loopback.
fn browsable_url(mut addr: SocketAddr) -> String {
    if addr.ip().is_unspecified() {
        addr.set_ip(match addr {
            SocketAddr::V4(_) => std::net::Ipv4Addr::LOCALHOST.into(),
            SocketAddr::V6(_) => std::net::Ipv6Addr::LOCALHOST.into(),
        });
    }
    format!("http://{addr}")
}

/// CORS eksplisit per origin. `Content-Disposition` diekspos agar frontend bisa
/// membaca nama file unduhan; `X-Request-Id` untuk pelaporan error.
fn cors(origins: &[String]) -> CorsLayer {
    let origins = origins.iter().filter_map(|o| o.parse().ok());
    CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE, header::ACCEPT])
        .expose_headers([request_id::HEADER, header::CONTENT_DISPOSITION])
        .max_age(Duration::from_secs(3600))
}

pub async fn not_found() -> AppError {
    AppError::NotFound("Endpoint tidak ditemukan".into())
}

async fn method_not_allowed() -> AppError {
    AppError::MethodNotAllowed
}

/// `<binary> migrate`: terapkan migration memakai `MIGRATION_DATABASE_URL`
/// (user owner schema), lalu keluar. Aplikasi sendiri cukup memakai user DML.
async fn migrate_command(app: &'static Migrator) -> std::io::Result<()> {
    let app_env = config::load_env().unwrap_or_else(|e| {
        eprintln!("konfigurasi tidak valid: {e}");
        std::process::exit(1);
    });
    let json_logs = std::env::var("LOG_JSON")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(app_env == AppEnv::Production);
    init_tracing(json_logs);
    let url = config::migration_database_url().unwrap_or_else(|e| fatal(e));
    let pool = db::connect_for_migration(&url)
        .await
        .unwrap_or_else(|e| fatal(format!("gagal konek ke database: {e}")));
    db::migrate(&pool, app)
        .await
        .unwrap_or_else(|e| fatal(format!("migration gagal: {e}")));
    tracing::info!("migration selesai");
    Ok(())
}

fn fatal(msg: String) -> ! {
    tracing::error!("{msg}");
    std::process::exit(1);
}

fn init_tracing(json_logs: bool) {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,sqlx=warn"));
    let builder = fmt().with_env_filter(filter).with_target(false);
    if json_logs {
        builder.json().flatten_event(true).init();
    } else {
        builder.init();
    }
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, http::Request, routing::get};
    use tower::ServiceExt;

    use super::*;

    #[tokio::test]
    async fn cors_exposes_request_id_and_content_disposition() {
        let origins = vec!["http://localhost:3000".to_string()];
        let app = Router::new()
            .route("/x", get(|| async { "ok" }))
            .layer(cors(&origins));
        let req = Request::get("/x")
            .header(header::ORIGIN, "http://localhost:3000")
            .body(Body::empty())
            .unwrap();
        let res = app.oneshot(req).await.unwrap();
        let exposed = res
            .headers()
            .get(header::ACCESS_CONTROL_EXPOSE_HEADERS)
            .unwrap()
            .to_str()
            .unwrap()
            .to_ascii_lowercase();
        assert!(exposed.contains("x-request-id"), "{exposed}");
        assert!(exposed.contains("content-disposition"), "{exposed}");
    }

    #[test]
    fn browsable_url_replaces_wildcard_with_loopback() {
        assert_eq!(
            browsable_url("0.0.0.0:8080".parse().unwrap()),
            "http://127.0.0.1:8080"
        );
        assert_eq!(browsable_url("[::]:80".parse().unwrap()), "http://[::1]:80");
        assert_eq!(
            browsable_url("192.168.1.5:3000".parse().unwrap()),
            "http://192.168.1.5:3000"
        );
    }
}
