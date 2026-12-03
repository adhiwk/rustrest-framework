# rustrest Framework + Upload File Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Pecah `backend-rust` menjadi library `rustrest` (fondasi API) + aplikasi `apps/api` (posts), lalu tambahkan modul storage/upload (local + S3, privat + publik).

**Architecture:** Cargo workspace. `crates/rustrest` memiliki semua yang umum (config, error, respons, validasi, paginasi, middleware HTTP, auth, RBAC, storage, migration framework, server builder) dan state `Ctx`. `apps/api` hanya berisi domain posts + `main` yang merakit `rustrest::Server`. Migration framework dicatat di `_rustrest_migrations`, migration aplikasi di `_sqlx_migrations`.

**Tech Stack:** Rust 2024, axum 0.8 (semula actix-web 4, lihat catatan revisi), sqlx 0.9 (makro compile-time, cache `.sqlx/` di root workspace), PostgreSQL, object_store 0.14 (`aws` feature), infer 0.22.

> **Catatan revisi (2026-12-03): lapisan HTTP pindah dari actix-web ke axum 0.8.**
> Rencana ini sudah selesai dieksekusi dan dibiarkan sebagai catatan historis, jadi nama
> tipe actix di bawah tidak diubah. Padanannya sekarang:
>
> | Di rencana (actix) | Sekarang (axum) |
> |---|---|
> | `web::Data<Ctx>` / `web::Data<T>` | `Extension<Ctx>` / `Extension<T>` (`Ctx` = `Arc` di dalam) |
> | `routes(cfg: &mut web::ServiceConfig)` | `routes() -> axum::Router`; `Server::routes(Router)` |
> | `.wrap(from_fn(guard::permission(..)))` | `handler.layer(guard::permission(..))` atau `.route_layer(..)` |
> | `HttpResponse` | `axum::response::Response` |
> | `actix-multipart` | `axum::extract::Multipart` (multer) |
> | `actix-governor` | `governor` langsung (`http::rate_limit::Limiter`) |
> | `tracing-actix-web` + `expose_request_id` | `http::request_id` (UUID v7, span + header `X-Request-Id`) |
> | `Server::prepare(ctx)` + `Mounted::configure` | `Server::router(ctx) -> Router` |
> | `actix_web::test` | `tower::ServiceExt::oneshot` + `MockConnectInfo` |

**Spec:** `docs/superpowers/specs/2026-12-01-rustrest-framework-design.md`

## Global Constraints

- Semua perilaku & jaminan keamanan sekarang tetap: bind parameter, validasi DTO, rate limit login, anti user-enumeration (DUMMY_HASH), security headers, CORS eksplisit, pemisahan role DB, `migrate` subcommand, staging/production menolak start bila migration pending.
- Semua query SQL memakai makro `sqlx::query!`/`query_as!`/`query_scalar!` kecuali `ensure_migrated` dan `/health`. Cache `.sqlx/` di root workspace, diperbarui dengan `scripts/sqlx-prepare.sh`.
- Pesan error/log berbahasa Indonesia, konsisten dengan kode sekarang.
- Belum ter-deploy: tidak ada kode transisi migration; DB dev boleh di-drop & dibuat ulang.
- Tipe file ditentukan dari magic bytes, tidak pernah dari `Content-Type`/nama client. SVG/HTML tidak pernah diizinkan.
- Key objek: `public/YYYY/MM/<uuid>.<ext>` atau `private/YYYY/MM/<uuid>.<ext>`; ext dari tipe terdeteksi.
- Default: `UPLOAD_MAX_BYTES=10485760`, `DOWNLOAD_URL_TTL_SECS=300`, `STORAGE_DRIVER=local`, `STORAGE_LOCAL_ROOT=./storage`, nama asli maks 255 karakter.
- Visibility tidak bisa diubah setelah upload.
- Kerja di branch `feat/rustrest-framework`, bukan `main`.

## Review Focus

1. Multipart tanpa field `file`, dengan dua field `file`, atau file 0 byte → 400, tanpa objek/baris tersisa (test di Task 6).
2. Client memutus koneksi di tengah upload / stream error → upload multipart di-abort, tidak ada baris DB, tidak ada objek (test di Task 5 dengan stream yang error).
3. Path publik berisi `..`, `%2e%2e`, key `private/...`, ekstensi di luar daftar, atau uuid tidak valid → 404 tanpa menyentuh filesystem (test di Task 6).
4. Pemilik file dihapus (`owner_id` NULL) → hanya `files.manage` yang bisa lihat/unduh/hapus; pemilik lama tidak relevan (test di Task 6).
5. File lebih pendek dari signature magic bytes (mis. 3 byte) atau policy `max_bytes` lebih besar dari `UPLOAD_MAX_BYTES` → 415 tanpa panic / batas dijepit ke global (test di Task 5).

---

### Task 1: Branch, commit pekerjaan tertunda, workspace skeleton

Pure move, tanpa perubahan perilaku.

**Files:**
- Create: `Cargo.toml` (workspace: `members = ["crates/rustrest", "apps/api"]`, `resolver = "3"`, `[workspace.dependencies]` berisi semua dependensi sekarang dengan versi sama, `[profile.release]` dipindah ke sini)
- Create: `crates/rustrest/Cargo.toml`, `crates/rustrest/src/lib.rs` (kosong, `//! rustrest`)
- Move: `src/` → `apps/api/src/`, `migrations/` → `apps/api/migrations/`; `apps/api/Cargo.toml` (`name = "backend-rust"` agar unit systemd tetap valid, deps `.workspace = true`)
- Modify: `scripts/sqlx-prepare.sh` (`cargo clean -p backend-rust -p rustrest`, cache tetap di root `.sqlx/`)

- [ ] **Step 1:** `git checkout -b feat/rustrest-framework`; commit pekerjaan sqlx compile-time yang belum di-commit (`refactor: compile-time checked queries`), lalu commit spec & plan (`docs: rustrest framework design & plan`).
- [ ] **Step 2:** Buat workspace & pindahkan file (`git mv`). `sqlx::migrate!()` di `apps/api/src/db.rs` tetap menunjuk `./migrations` (relatif ke `CARGO_MANIFEST_DIR` crate).
- [ ] **Step 3:** Verifikasi: `./scripts/sqlx-prepare.sh` → "cache diperbarui: 33 query"; `env -u DATABASE_URL SQLX_OFFLINE=true cargo clippy --all-targets` bersih; `cargo test` → 6 passed; `cargo run -p backend-rust` start dan `/health` 200.
- [ ] **Step 4:** Commit `refactor: cargo workspace (crates/rustrest + apps/api)`.

### Task 2: Pindahkan modul umum tanpa state ke `rustrest`

**Files:**
- Create di `crates/rustrest/src/`: `config.rs` (dari `apps/api/src/config.rs`; `required`/`parse_or` jadi `pub`), `error.rs`, `response.rs`, `validation.rs` (isi `dto/mod.rs`: `ValidatedRequest`, `plain_text`), `pagination.rs` (`PageQuery` dari `dto/pagination.rs` + `paginate()` dari `repository/mod.rs`), `http/mod.rs`, `http/request_id.rs`, `http/rate_limit.rs`, `http/security.rs` (`security_headers()` dari main), `http/extractors.rs` (`json_config`, `path_config`, `query_config` dari `handler/mod.rs`)
- Modify: `crates/rustrest/src/lib.rs` (deklarasi modul + `pub mod prelude` berisi `AppError, AppResult, ValidatedRequest, PageQuery, response`)
- Modify: `apps/api` — hapus file yang dipindah, `use rustrest::...`

**Interfaces:**
- Produces: `rustrest::config::{Config, AppEnv, SuperAdminSeed, load_env, required, parse_or, migration_database_url}`, `rustrest::error::{AppError, AppResult}`, `rustrest::response::{ok, success, paginated, PageMeta}`, `rustrest::validation::{ValidatedRequest, plain_text}`, `rustrest::pagination::{PageQuery, paginate}`, `rustrest::http::{rate_limit::{limiter, Limiter}, request_id::expose_request_id, security::security_headers, extractors::{json_config, path_config, query_config}}`

- [ ] **Step 1:** Pindahkan; unit test yang sudah ada ikut berpindah bersama kodenya.
- [ ] **Step 2:** Tambah varian `AppError::PayloadTooLarge(String)` (413) dan `AppError::UnsupportedMediaType(String)` (415), dengan test `error_status_codes` yang mengecek kedua status.
- [ ] **Step 3:** Verifikasi seperti Task 1 Step 3 (test bertambah 1).
- [ ] **Step 4:** Commit `refactor: move stateless core modules into rustrest`.

### Task 3: `Ctx`, auth, RBAC, dan migration dua lapis di `rustrest`

**Files:**
- Create: `crates/rustrest/src/ctx.rs`, `crates/rustrest/src/db.rs`, `crates/rustrest/src/auth/{mod,service,extractor,handler,repo,dto}.rs`, `crates/rustrest/src/rbac/{mod,service,repo,guard,handler,dto,domain}.rs`, `crates/rustrest/src/users/{mod,handler,service}.rs`
- Create: `crates/rustrest/migrations/0001_create_users.{up,down}.sql` (tanpa kolom `role`), `0002_create_rbac.{up,down}.sql` (tanpa langkah migrasi data `users.role`; seed permission `users.view`, `roles.manage`, `files.upload`, `files.publish`, `files.manage`; role `admin` mendapat semuanya, role `user` mendapat `files.upload`)
- Modify: `apps/api/migrations/` → satu migration `20261201000001_create_posts.{up,down}.sql` berisi tabel posts + seed permission `posts.view`, `posts.create`, `posts.manage` + grant ke `admin` (semua) dan `user` (`view`,`create`). Down menghapus permission tersebut.

**Interfaces:**
- Produces:
  - `pub struct Ctx { pub pool: PgPool, pub config: Arc<Config>, pub auth: AuthService, pub rbac: RbacService, pub users: UserService }` (field `storage` ditambah di Task 5); `Ctx::new(pool: PgPool, config: Arc<Config>) -> Ctx`
  - `rustrest::auth::AuthUser` (API sama dengan sekarang: `id, roles, permissions, has_role, can, can_any, ...`), membaca `web::Data<Ctx>`
  - `rustrest::rbac::guard::{role, permission, role_or_permission}` (signature sama dengan `middleware/rbac.rs` sekarang)
  - `rustrest::db::{connect(&Config), connect_for_migration(&str), migrate(pool, app: &Migrator), ensure_migrated(pool, app: &Migrator) -> Result<(), String>}`; migrator framework statis dengan `dangerous_set_table_name("_rustrest_migrations")`, dijalankan sebelum migrator aplikasi.
  - `rustrest::auth::routes(cfg, auth_limiter: &Limiter)`, `rustrest::rbac::routes(cfg)`, `rustrest::users::routes(cfg)`: masing-masing mendaftarkan route yang sama persis dengan sekarang di bawah scope yang diberikan pemanggil.

- [ ] **Step 1: Test** `crates/rustrest/tests/migrate.rs::framework_and_app_migrations_use_separate_tables`: pada schema baru (`CREATE SCHEMA rr_test_<uuid>` + `SET search_path` lewat `after_connect`), `migrate(pool, &app_migrator)` membuat `_rustrest_migrations` (2 baris) dan `_sqlx_migrations` (1 baris dari migrator uji `crates/rustrest/tests/fixtures/app_migrations`); dijalankan dua kali tanpa error; `ensure_migrated` → `Ok`. Schema di-drop di akhir. Test dilewati (return awal + `eprintln!`) bila `DATABASE_URL` tidak diset.
- [ ] **Step 2:** Jalankan → FAIL (modul belum ada).
- [ ] **Step 3:** Pindahkan auth/RBAC/users ke `rustrest`, buat `Ctx`, `db.rs`, migration baru. Post service tetap di `apps/api` dan memakai `AuthUser` dari `rustrest`.
- [ ] **Step 4:** Drop & buat ulang DB dev (`dropdb`/`createdb` atau `DROP SCHEMA public CASCADE; CREATE SCHEMA public;`), jalankan `./scripts/sqlx-prepare.sh`, lalu test → PASS, clippy offline bersih.
- [ ] **Step 5:** Commit `feat: rustrest Ctx, auth, rbac, two-layer migrations`.

### Task 4: `Server` builder dan `apps/api` tipis

**Files:**
- Create: `crates/rustrest/src/server.rs`, `crates/rustrest/src/health.rs`
- Modify: `apps/api/src/main.rs` (≈30 baris), `apps/api/src/posts/{mod,domain,dto,repo,service,handler}.rs` (pindahan dari layer lama), hapus `apps/api/src/{handler,service,repository,dto,domain,middleware,state.rs,...}` yang tersisa

**Interfaces:**
- Produces:
  ```rust
  pub enum Builtin { Auth, Rbac, Users, Files }
  impl Server {
      pub fn from_env() -> Self;                                  // load config + tracing; exit(1) bila invalid
      pub fn migrations(self, m: &'static Migrator) -> Self;
      pub fn state<T: 'static>(self, f: impl Fn(&Ctx) -> T + Send + Clone + 'static) -> Self; // didaftarkan sebagai web::Data<T>
      pub fn routes(self, f: fn(&mut web::ServiceConfig)) -> Self; // dipasang di dalam scope /api/v1
      pub fn without(self, b: Builtin) -> Self;
      pub async fn run(self) -> std::io::Result<()>;              // subcommand serve|migrate, seeding super-admin, urutan middleware sama dengan main.rs sekarang
  }
  ```
  `Builtin::Files` hanya berefek setelah Task 6.

- [ ] **Step 1:** Implementasi; `apps/api/src/main.rs` persis seperti contoh di spec (bagian "Server builder").
- [ ] **Step 2:** Verifikasi end-to-end (server berjalan): ulangi smoke test sesi sebelumnya — login super-admin `slackware@rustrest.api`, `/auth/me` (roles `super-admin`), CRUD post, list users (meta), roles, permissions, buat role + sync permission (nama tidak dikenal → 422), sync role & permission user, hapus role → semua sama dengan sebelum refactor. `backend-rust migrate` berjalan dua kali tanpa error. `APP_ENV=staging RUN_MIGRATIONS=false` dengan migration aplikasi belum diterapkan → menolak start dengan pesan yang menyebut migration tersebut.
- [ ] **Step 3:** Commit `feat: rustrest Server builder; apps/api becomes thin consumer`.

### Task 5: Inti storage (tanpa HTTP)

**Files:**
- Create: `crates/rustrest/src/storage/{mod,config,policy,detect,key,store}.rs`
- Modify: `crates/rustrest/src/config.rs` (field `storage: StorageConfig`, `upload_max_bytes: u64`, `download_url_ttl: Duration`), `crates/rustrest/src/ctx.rs` (field `pub storage: Storage`), `.env.example`
- Deps: `object_store = { version = "0.14", features = ["aws"] }`, `infer = "0.22"`, `bytes`

**Interfaces:**
- Produces:
  ```rust
  pub enum Visibility { Private, Public }                       // serde lowercase; sqlx text
  pub enum StorageDriver { Local { root: PathBuf }, S3 { bucket, region, endpoint: Option<String>, force_path_style: bool } }
  pub struct StorageConfig { pub driver: StorageDriver, pub public_base_url: String }
  pub struct UploadPolicy { /* max_bytes, allowed: Vec<&'static str> (mime), visibility */ }
  impl UploadPolicy { pub fn images()->Self; pub fn documents()->Self; pub fn allow(self,&[&'static str])->Self; pub fn max_bytes(self,u64)->Self; pub fn public(self)->Self }
  pub fn detect(head: &[u8]) -> Option<(&'static str /*mime*/, &'static str /*ext*/)>; // hanya jpeg,png,webp,gif,pdf
  pub fn object_key(v: Visibility, ext: &str, now: DateTime<Utc>, id: Uuid) -> String;
  pub fn sanitize_name(raw: &str) -> String;                    // buang path, kontrol, '<' '>' '"'; maks 255 char; kosong → "file"
  pub struct Stored { pub key: String, pub mime: &'static str, pub size: u64 }
  #[derive(Clone)] pub struct Storage { /* Arc<dyn ObjectStore>, driver, public_base_url, global_max, ttl */ }
  impl Storage {
      pub fn from_config(c: &Config) -> Result<Self, String>;
      pub fn in_memory(public_base_url: &str, global_max: u64) -> Self;          // untuk test
      pub async fn put_stream<S: Stream<Item = Result<Bytes, AppError>> + Unpin>(&self, s: S, policy: &UploadPolicy) -> AppResult<Stored>;
      pub async fn delete(&self, key: &str) -> AppResult<()>;
      pub fn public_url(&self, key: &str) -> String;
      pub async fn signed_get_url(&self, key: &str, download_name: &str) -> AppResult<Option<String>>; // Some untuk S3, None untuk local
      pub async fn open(&self, key: &str) -> AppResult<(impl Stream<Item = Result<Bytes, AppError>>, u64)>; // untuk local
  }
  ```
- `put_stream`: buffer awal sampai 262 byte (atau stream habis) → `detect` → tolak 415 bila `None` atau tidak ada di policy; batas efektif = `min(policy.max_bytes, global_max)`; tulis lewat `put_multipart` + `WriteMultipart`; lewat batas → `abort()` + 413; error stream → `abort()` + teruskan error. 0 byte → 400.
- `from_config` S3: `AmazonS3Builder::from_env()` lalu bucket/region/endpoint/`with_virtual_hosted_style_request(!force_path_style)`; `S3` tanpa `S3_BUCKET` atau tanpa `STORAGE_PUBLIC_BASE_URL` → `Err`. Local: buat `root` bila belum ada; `public_base_url` default `"/storage"`.

- [ ] **Step 1: Tests** di `storage/*` (unit) dan `crates/rustrest/tests/storage.rs` (memakai `Storage::in_memory`):
  - `detect_png_jpeg_webp_gif_pdf` (byte signature nyata) → mime & ext benar; `detect_svg_html_returns_none`; `detect_three_bytes_returns_none`
  - `object_key_format`: `object_key(Public,"png",2026-12-01,uuid)` == `"public/2026/12/<uuid>.png"`
  - `sanitize_name`: `"../../etc/passwd"`→`"passwd"`, `"a<b>.png"`→`"ab.png"`, 300 char → 255, `""`→`"file"`
  - `put_png_ok` (Stored.mime `image/png`, size benar, key `private/...`)
  - `html_disguised_as_png_rejected_415` (isi `<html>`)
  - `over_policy_limit_413_and_no_object_left` (list store kosong setelahnya)
  - `policy_max_clamped_to_global` (policy 10 MB, global 1 KB, kirim 2 KB → 413)
  - `stream_error_aborts_and_no_object_left`
  - `empty_stream_400`
  - `public_url_joins_base` (`"https://cdn.x/"` + key, tanpa double slash)
  - `s3_config_without_bucket_is_error`
- [ ] **Step 2:** Run `cargo test -p rustrest storage` → FAIL.
- [ ] **Step 3:** Implementasi.
- [ ] **Step 4:** Run → PASS; clippy bersih.
- [ ] **Step 5:** Commit `feat: rustrest storage core (local/s3/in-memory, policy, type sniffing)`.

### Task 6: Tabel `files`, FileService, route API & route publik

**Files:**
- Create: `crates/rustrest/migrations/0003_create_files.{up,down}.sql`: `files(id uuid pk default gen_random_uuid(), owner_id uuid null references users(id) on delete set null, driver varchar(16) not null, key text not null unique, visibility varchar(8) not null check (visibility in ('private','public')), original_name varchar(255) not null, mime varchar(100) not null, size_bytes bigint not null check (size_bytes >= 0), created_at timestamptz not null default now())` + index `owner_id`
- Create: `crates/rustrest/src/storage/{repo,service,handler,dto}.rs`
- Modify: `crates/rustrest/src/server.rs` (daftar route files + route publik bila `Builtin::Files` aktif; limiter upload tersendiri `UPLOAD_RATE_LIMIT_PER_MINUTE` default 30, burst 10), `crates/rustrest/src/http/security.rs` (route `/storage/public/*` tidak memakai `Cache-Control: no-store`)
- Deps: `actix-multipart = "0.8"`

**Interfaces:**
- Consumes: `Storage`, `UploadPolicy`, `AuthUser`, `Ctx`
- Produces:
  ```rust
  pub struct FileRecord { pub id: Uuid, pub owner_id: Option<Uuid>, pub driver: String, pub key: String, pub visibility: Visibility, pub original_name: String, pub mime: String, pub size_bytes: i64, pub created_at: DateTime<Utc> }
  impl FileService {
      pub async fn store_multipart(&self, payload: Multipart, policy: &UploadPolicy, actor: &AuthUser) -> AppResult<FileRecord>; // tepat satu field "file"
      pub async fn get(&self, id: Uuid, actor: &AuthUser) -> AppResult<FileRecord>;              // pemilik atau files.manage, else 403; tidak ada → 404
      pub async fn download(&self, id: Uuid, actor: &AuthUser) -> AppResult<HttpResponse>;     // local: stream attachment; s3: 302 presigned
      pub async fn delete(&self, id: Uuid, actor: &AuthUser) -> AppResult<()>;
      pub fn public_url(&self, f: &FileRecord) -> Option<String>;
  }
  ```
  Field `files: FileService` ditambah ke `Ctx`. `FileResponse` = `FileRecord` tanpa `driver`/`key` + `url: Option<String>`.
- Route (`/api/v1/files`): `POST ""` (`files.upload`; field opsional `visibility` sebelum field `file`; `public` butuh `files.publish`; policy = `UPLOAD_ALLOWED` env, default `images,documents`), `GET /{id}`, `GET /{id}/download`, `DELETE /{id}` → 204.
- Route publik (local saja): `GET /storage/public/{yyyy}/{mm}/{name}`; regex `^\d{4}$`, `^\d{2}$`, `^[0-9a-f-]{36}\.(jpg|png|webp|gif|pdf)$` + `Uuid::parse_str`; header `Content-Type` dari ext, `nosniff`, `Cache-Control: public, max-age=31536000, immutable`, `Content-Disposition: inline`.
- Urutan konsistensi: objek dulu → insert baris (gagal → hapus objek, kembalikan error). Hapus: delete baris (`RETURNING key`) → delete objek (gagal → `tracing::warn!` saja).

- [ ] **Step 1: Test E2E** `crates/rustrest/tests/files_http.rs` memakai `actix_web::test` + `Server`-style app dengan `Storage::in_memory` dan schema DB uji (pola Task 3; skip bila `DATABASE_URL` kosong):
  - `upload_png_returns_201_with_metadata` (tanpa `url` untuk privat)
  - `upload_public_requires_files_publish_403` lalu dengan permission → 201 + `url` = `public_base_url/public/...`
  - `upload_without_file_field_400`, `upload_two_file_fields_400`, `upload_empty_file_400` → tidak ada baris & objek
  - `fake_png_415`, `too_large_413`
  - `other_user_get_download_delete_403`; `files_manage_can_access`
  - `owner_deleted_only_manage_can_access` (hapus user → `owner_id` NULL)
  - `delete_removes_row_and_object` → GET berikutnya 404
  - `public_route_serves_public_file_without_token` (driver local di tempdir), `public_route_rejects_traversal_private_and_bad_ext_404` (`..%2f`, `private/...`, `.svg`, uuid rusak)
  - `public_route_has_immutable_cache_header`
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implementasi + `./scripts/sqlx-prepare.sh`.
- [ ] **Step 4:** Run → PASS; clippy offline bersih; smoke manual dengan `curl -F file=@...` ke server dev (driver local): upload privat, unduh (header attachment), upload publik dan buka `url` tanpa token.
- [ ] **Step 5:** Commit `feat: file uploads (files table, API, public serving)`.

### Task 7: Proxy, dokumentasi, contoh env

**Files:**
- Modify: `deploy/Caddyfile` (blok `handle /api/v1/files*` dengan `request_body max_size 10MB`; sisanya tetap 1MB; opsional `handle_path /storage/public/*` → `file_server` dari `STORAGE_LOCAL_ROOT/public` dengan header nosniff + cache immutable, dikomentari), `deploy/nginx.conf` (`location /api/v1/files { client_max_body_size 10m; ... }`, sisanya 1m)
- Create: `crates/rustrest/README.md` (untuk tim: cara menambah ke proyek via git+tag, contoh `main`, env lengkap, membuat route sendiri dengan `AuthUser`/guard, migration aplikasi, upload di route sendiri dengan `UploadPolicy`, contoh bucket policy S3 `s3:GetObject` hanya `arn:aws:s3:::<bucket>/public/*`, checklist uji S3 staging), `deploy/s3-public-read-policy.json`
- Modify: `README.md` (root: struktur workspace, cara menjalankan `apps/api`), `.env.example` (variabel storage & upload), `deploy/backend-rust*.service` (path binary bila berubah; `ReadWritePaths=` untuk `STORAGE_LOCAL_ROOT`)

- [ ] **Step 1:** Validasi: `caddy validate --config deploy/Caddyfile --adapter caddyfile` dan `nginx -t -c` (lewati dengan catatan bila binary tidak ada).
- [ ] **Step 2:** Verifikasi akhir: `env -u DATABASE_URL SQLX_OFFLINE=true cargo clippy --all-targets` bersih, `cargo test --workspace` lulus (dengan `DATABASE_URL` diset agar test DB ikut jalan), `git status` tidak ada file tak terduga (`storage/` lokal di `.gitignore`).
- [ ] **Step 3:** Commit `docs: rustrest README, proxy upload limits, S3 public policy`.
