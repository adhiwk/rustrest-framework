//! Perakitan aplikasi: subcommand `serve|migrate`, config, tracing, migration,
//! seeding super-admin, middleware (urutan tetap), route bawaan + route aplikasi.
//!
//! ```ignore
//! rustrest::Server::from_env()
//!     .migrations(&MIGRATIONS)
//!     .state(|ctx| PostService::new(ctx.pool.clone()))
//!     .routes(posts::routes)
//!     .run()
//!     .await
//! ```

use std::sync::Arc;

use actix_cors::Cors;
use actix_governor::Governor;
use actix_web::{
    App, HttpResponse, HttpServer,
    http::{Method, header},
    middleware::from_fn,
    web,
};
use sqlx::migrate::Migrator;
use tracing_actix_web::TracingLogger;
use tracing_subscriber::{EnvFilter, fmt};

use crate::{
    auth,
    config::{self, AppEnv, Config},
    ctx::Ctx,
    db,
    error::AppError,
    health,
    http::{
        extractors::{json_config, path_config, query_config},
        rate_limit::{self, Limiter},
        request_id,
        security::security_headers,
    },
    rbac,
    storage::{self, Storage},
    users, welcome,
};

static NO_MIGRATIONS: Migrator = Migrator::DEFAULT;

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

type StateFactory = Box<dyn FnOnce(&Ctx) -> Registrar>;
type Registrar = Arc<dyn Fn(&mut web::ServiceConfig) + Send + Sync>;
type RoutesFn = fn(&mut web::ServiceConfig);

pub struct Server {
    migrations: &'static Migrator,
    states: Vec<StateFactory>,
    routes: Vec<RoutesFn>,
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

    /// State aplikasi, dibuat sekali dari `Ctx` lalu didaftarkan sebagai `web::Data<T>`.
    pub fn state<T: Send + Sync + 'static>(mut self, f: impl FnOnce(&Ctx) -> T + 'static) -> Self {
        self.states.push(Box::new(move |ctx| {
            let data = web::Data::new(f(ctx));
            Arc::new(move |cfg: &mut web::ServiceConfig| {
                cfg.app_data(data.clone());
            })
        }));
        self
    }

    /// Route aplikasi, dipasang di dalam scope `/api/v1`.
    pub fn routes(mut self, f: RoutesFn) -> Self {
        self.routes.push(f);
        self
    }

    pub fn without(mut self, b: Builtin) -> Self {
        self.disabled.push(b);
        self
    }

    /// Wujudkan state & limiter sekali; hasilnya dipasang ke setiap worker
    /// (atau ke `App` buatan sendiri, mis. di test) lewat [`Mounted::configure`].
    pub fn prepare(self, ctx: web::Data<Ctx>) -> Mounted {
        let auth_limiter = rate_limit::limiter(
            &ctx.config.trusted_proxies,
            60_000 / ctx.config.auth_rate_limit_per_minute.max(1),
            ctx.config.auth_rate_limit_burst,
        );
        let upload_limiter = rate_limit::limiter(
            &ctx.config.trusted_proxies,
            60_000 / ctx.config.upload_rate_limit_per_minute.max(1),
            ctx.config.upload_rate_limit_burst,
        );
        let global_limiter = rate_limit::limiter(
            &ctx.config.trusted_proxies,
            1000 / ctx.config.rate_limit_per_second.max(1),
            ctx.config.rate_limit_burst,
        );
        Mounted {
            global_limiter,
            upload_limiter,
            states: self.states.into_iter().map(|f| f(&ctx)).collect(),
            ctx,
            routes: self.routes,
            disabled: self.disabled,
            auth_limiter,
        }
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
        let ctx = web::Data::new(Ctx::new(pool, config.clone(), storage));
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

        let mounted = self.prepare(ctx);
        let bind = (config.host.clone(), config.port);
        let app_env = config.app_env;

        let server = HttpServer::new(move || {
            // Urutan wrap: yang terakhir dipasang = paling luar.
            App::new()
                .configure(|c| mounted.configure(c))
                .wrap(cors(&config.cors_allowed_origins))
                .wrap(security_headers())
                .wrap(from_fn(request_id::expose_request_id))
                .wrap(TracingLogger::default())
        })
        .bind(bind)?
        .shutdown_timeout(30);
        for addr in server.addrs() {
            tracing::info!(env = ?app_env, "server berjalan di {}", browsable_url(addr));
        }
        server.run().await
    }
}

/// URL yang bisa langsung diklik untuk alamat yang di-bind. Alamat wildcard
/// (`0.0.0.0` / `::`) tidak bisa dibuka di browser, jadi diganti loopback.
fn browsable_url(mut addr: std::net::SocketAddr) -> String {
    if addr.ip().is_unspecified() {
        addr.set_ip(match addr {
            std::net::SocketAddr::V4(_) => std::net::Ipv4Addr::LOCALHOST.into(),
            std::net::SocketAddr::V6(_) => std::net::Ipv6Addr::LOCALHOST.into(),
        });
    }
    format!("http://{addr}")
}

/// Hasil [`Server::prepare`]: murah di-clone, dipasang per worker.
#[derive(Clone)]
pub struct Mounted {
    ctx: web::Data<Ctx>,
    states: Vec<Registrar>,
    routes: Vec<RoutesFn>,
    disabled: Vec<Builtin>,
    global_limiter: Limiter,
    auth_limiter: Limiter,
    upload_limiter: Limiter,
}

impl Mounted {
    fn enabled(&self, b: Builtin) -> bool {
        !self.disabled.contains(&b)
    }

    pub fn configure(&self, cfg: &mut web::ServiceConfig) {
        cfg.app_data(self.ctx.clone())
            .app_data(json_config())
            .app_data(path_config())
            .app_data(query_config());
        for register in &self.states {
            register(cfg);
        }
        // File publik (untuk <img src>) di luar rate limit global: satu halaman bisa
        // memuat puluhan gambar sekaligus. Path divalidasi ketat sebelum menyentuh disk.
        if self.enabled(Builtin::Files) && self.ctx.storage.driver() != "s3" {
            storage::public_routes(cfg);
        }

        let mut api = web::scope("/api/v1");
        if self.enabled(Builtin::Auth) {
            let limiter = self.auth_limiter.clone();
            let registration = self.ctx.config.auth_registration;
            api = api.configure(move |c| auth::routes(c, &limiter, registration));
        }
        if self.enabled(Builtin::Users) {
            api = api.configure(users::routes);
        }
        if self.enabled(Builtin::Rbac) {
            api = api.configure(rbac::routes);
        }
        if self.enabled(Builtin::Files) {
            let limiter = self.upload_limiter.clone();
            api = api.configure(move |c| storage::routes(c, &limiter));
        }
        for routes in &self.routes {
            api = api.configure(*routes);
        }
        cfg.service(
            web::scope("")
                .wrap(Governor::new(&self.global_limiter))
                .route("/health", web::get().to(health::health))
                .configure(|c| {
                    if self.enabled(Builtin::Welcome) {
                        welcome::routes(c);
                    }
                })
                .service(api)
                .default_service(web::to(not_found)),
        );
    }
}

/// CORS eksplisit per origin. `Content-Disposition` diekspos agar frontend bisa
/// membaca nama file unduhan; `X-Request-Id` untuk pelaporan error.
fn cors(origins: &[String]) -> Cors {
    origins
        .iter()
        .fold(Cors::default(), |c, origin| c.allowed_origin(origin))
        .allowed_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
        .allowed_headers([header::AUTHORIZATION, header::CONTENT_TYPE, header::ACCEPT])
        .expose_headers([
            header::HeaderName::from_static("x-request-id"),
            header::CONTENT_DISPOSITION,
        ])
        .max_age(3600)
}

pub async fn not_found() -> Result<HttpResponse, AppError> {
    Err(AppError::NotFound("Endpoint tidak ditemukan".into()))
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
    use actix_web::{App, HttpResponse, test, web};

    use super::*;

    #[actix_web::test]
    async fn cors_exposes_request_id_and_content_disposition() {
        let origins = vec!["http://localhost:3000".to_string()];
        let app = test::init_service(
            App::new()
                .route("/x", web::get().to(HttpResponse::Ok))
                .wrap(cors(&origins)),
        )
        .await;
        let req = test::TestRequest::get()
            .uri("/x")
            .insert_header((header::ORIGIN, "http://localhost:3000"))
            .to_request();
        let res = test::call_service(&app, req).await;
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
}
