# rustrest

Fondasi REST API internal: Axum 0.8 (tokio + tower) + PostgreSQL + sqlx 0.9. Satu dependensi
memberi config per environment, format respons/error seragam, request-id, security
headers, CORS, rate limit, auth JWT + Argon2, RBAC ala spatie/laravel-permission,
paginasi, perintah `migrate`, seeding super-admin, dan upload file (local/S3).

Aplikasi cukup menulis domain, route, dan migration-nya sendiri. Contoh lengkap:
`apps/api` di repo ini (domain posts).

## Memakai di proyek baru

```toml
# Cargo.toml
[dependencies]
rustrest = { git = "ssh://git@<host>/<org>/backend-rust.git", tag = "v0.1.0" }
axum = "0.8"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
sqlx = { version = "0.9", default-features = false, features = ["runtime-tokio", "tls-rustls", "postgres", "uuid", "chrono", "migrate", "macros"] }
```

```rust
// src/main.rs
mod posts;

use sqlx::migrate::Migrator;

static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

#[tokio::main]
async fn main() -> std::io::Result<()> {
    rustrest::Server::from_env()
        .migrations(&MIGRATIONS)                                   // migration aplikasi
        .state(|ctx| posts::PostService::new(ctx.pool.clone()))   // → Extension<PostService>
        .routes(posts::routes())                                  // dipasang di /api/v1
        .run()                                                    // `serve` | `migrate`
        .await
}
```

Binary yang dihasilkan menerima `serve` (default) dan `migrate`. Saat start, log
menampilkan URL yang bisa langsung diklik (`server berjalan di http://127.0.0.1:8080`).
Ctrl+C / SIGTERM menghentikan server dengan rapi: request yang sedang berjalan diberi
waktu hingga 30 detik.

### Route bawaan

| Grup (`Builtin`) | Path |
|---|---|
| — | `GET /health` |
| `Auth` | `/api/v1/auth/register`, `/auth/login`, `/auth/me`, `/auth/password`, `/auth/logout` |
| `Users` | `/api/v1/users` (list, create), `/users/{id}/access`, `/users/{id}/roles`, `/users/{id}/permissions`, `/users/{id}/password`, `/users/{id}/status` |
| `Rbac` | `/api/v1/roles`, `/api/v1/permissions` |
| `Files` | `/api/v1/files` + `/storage/public/...` (driver local) |
| `Welcome` | `GET /` halaman perkenalan rustrest (aset di `/_rustrest/*`) |

Matikan grup yang tidak dipakai: `.without(rustrest::Builtin::Files)`. Untuk API publik
yang tidak perlu menampilkan halaman perkenalan: `.without(rustrest::Builtin::Welcome)`.

## Feature

Integrasi yang menambah dependency berat ada di balik Cargo feature, supaya aplikasi
hanya meng-compile yang dipakai.

| Feature | Default | Isi |
|---|---|---|
| `s3` | ya | `STORAGE_DRIVER=s3` (AWS S3, MinIO, R2, dll.) dan presigned URL unduhan |

Tanpa S3 (storage local saja):

```toml
rustrest = { git = "...", tag = "v0.x.y", default-features = false }
```

Bila feature mati tetapi env memintanya (mis. `STORAGE_DRIVER=s3`), server menolak
start dengan pesan yang menyebut nama feature-nya.

### Menambah feature baru

1. Dependency di `[workspace.dependencies]` tanpa feature opsionalnya; di
   `crates/rustrest/Cargo.toml` jadikan `optional = true` (atau aktifkan sub-feature,
   seperti `s3 = ["object_store/aws"]`) dan daftarkan di `[features]`.
2. **Harus aditif.** Cargo menyatukan feature dari semua crate yang memakai rustrest,
   jadi menyalakan feature tidak boleh mematahkan kode yang ditulis tanpanya: jangan
   mengubah signature, field publik, atau varian enum menurut feature. Pilihan
   konfigurasinya tetap ada; tanpa feature, tolak saat start dengan pesan jelas.
3. Kumpulkan `cfg` di satu tempat, bukan di setiap pemakaian. Contoh `S3Handle` di
   `storage/store.rs`: tanpa feature tipenya `Infallible`, sehingga `Option<S3Handle>`
   selalu `None` dan alur kode lainnya tetap sama.
4. Tambahkan baris feature itu di `scripts/check-features.sh`, test untuk kedua kondisi
   (`#[cfg(feature = "..")]` / `#[cfg(not(..))]`), dan baris di tabel di atas.
5. Jalankan `scripts/check-features.sh` (memakai `-D warnings`: import/field yang hanya
   dipakai satu feature baru ketahuan di kombinasi lain).

Masukkan ke `default` hanya bila mematikannya akan mengejutkan aplikasi yang sudah ada.

## Menulis route sendiri

```rust
use axum::{Extension, Router, handler::Handler, response::Response, routing::get};
use rustrest::{prelude::*, rbac::guard};
use uuid::Uuid;

pub fn routes() -> Router {
    Router::new()
        .route("/invoices", get(list.layer(guard::permission("invoices.view"))))
        .route("/invoices/{id}", get(show).delete(delete))
}

async fn delete(
    Extension(svc): Extension<InvoiceService>,
    actor: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Response> {
    // Aturan kepemilikan di service: pemilik ATAU actor.can("invoices.manage").
    svc.delete(&actor, id).await?;
    Ok(response::no_content())
}
```

- State: `Extension(ctx): Extension<Ctx>` untuk layanan framework (`ctx.pool`,
  `ctx.auth`, `ctx.files`, ...) dan `Extension<T>` untuk state yang didaftarkan dengan
  `.state(..)`. `T` di-clone per request: simpan handle murah (`PgPool`) atau `Arc`.
- Extractor: pakai `Json`, `Path`, `Query` dari `rustrest::prelude` (bukan milik axum)
  agar error parsing tetap berformat JSON seragam (400, atau 413 bila body > 64 KiB).
- `AuthUser` (extractor): 401 bila token tidak valid. Berisi `id`, `roles`, `permissions`.
  `can(p)`/`can_any(ps)` meloloskan `super-admin`, sedangkan `has_role`/`has_permission_to` tidak.
- Guard route: `guard::permission("a|b")`, `guard::role("admin")`, `guard::role_or_permission(..)`.
  Per handler: `get(handler.layer(guard::permission(..)))` (butuh `axum::handler::Handler`);
  untuk semua route dalam satu router: `.route_layer(guard::permission(..))`.
  Belum login → 401, tidak berhak → 403.
- DTO: derive `validator::Validate`, implement `ValidatedRequest` (opsional `normalize`),
  lalu `Json(body): Json<T>` + `body.into_valid()?` → 422 dengan pesan per field.
- Respons: `response::ok`, `response::success(StatusCode::CREATED, ..)`,
  `response::paginated("OK", data, page.meta(total))`, `response::no_content()`.
- Error: kembalikan `AppError::{NotFound, Forbidden, Conflict, ...}`. Detail internal hanya masuk log
  (bersama `request_id`, yang juga dikirim ke klien lewat header `X-Request-Id`).
- Paginasi: `Query(page): Query<PageQuery>` + `rustrest::pagination::paginate(rows, total)`.

## Test

`Server::router(ctx)` mengembalikan `axum::Router` lengkap (route bawaan, middleware,
state), jadi test memanggilnya langsung tanpa membuka port. Rate limit butuh IP klien,
pasang `MockConnectInfo`:

```rust
use axum::extract::connect_info::MockConnectInfo;
use tower::ServiceExt; // oneshot

let app = rustrest::Server::new()
    .routes(posts::routes())
    .router(ctx)
    .layer(MockConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 4000))));
let res = app.oneshot(request).await.unwrap();
```

Helper lengkap (request builder, multipart, database terisolasi per test) ada di
`crates/rustrest/tests/common/mod.rs`.

## Sesi & token

Akun dikelola admin dengan `users.manage`: `POST /users` (cocok dipasangkan dengan
`AUTH_REGISTRATION=false`), reset password, dan nonaktifkan/aktifkan lewat
`PUT /users/{id}/status`. Menonaktifkan juga mencabut semua token, jadi mengaktifkan
kembali tidak menghidupkan token lama. Akun super-admin hanya bisa dikelola super-admin.


JWT berisi `sub` dan `ver` (`users.token_version`). Setiap request terautentikasi
membandingkan `ver` dengan database, jadi `POST /auth/logout` dan `PUT /auth/password`
langsung mencabut semua token user tersebut tanpa blocklist. Untuk memaksa logout
seorang user dari kode: `ctx.auth.revoke_tokens(user_id)`.

## Migration

Migration framework (users, RBAC, files) dicatat di tabel `_rustrest_migrations`;
migration aplikasi di `_sqlx_migrations`. `migrate` selalu menjalankan framework dulu,
jadi tabel aplikasi boleh punya foreign key ke `users`.

Permission milik aplikasi di-seed di migration aplikasi sendiri, contoh:

```sql
INSERT INTO permissions (name) VALUES ('invoices.view'), ('invoices.manage');
INSERT INTO role_has_permissions (role_id, permission_id)
SELECT r.id, p.id FROM roles r JOIN permissions p ON r.name = 'admin' AND p.name LIKE 'invoices.%';
```

Query memakai makro `sqlx::query!`/`query_as!` (dicek saat compile). Setelah
mengubah query/migration, perbarui cache `.sqlx/` (lihat `scripts/sqlx-prepare.sh`).
Setelah database dikosongkan, jalankan `migrate` pertama dengan `SQLX_OFFLINE=true`
karena makro tidak bisa mengecek ke database yang belum punya tabel.

## Upload file

Storage dipilih lewat env (`STORAGE_DRIVER=local|s3`, lihat tabel di bawah).
Route bawaan `POST /api/v1/files` (multipart):

```bash
curl -H "Authorization: Bearer $T" -F visibility=public -F file=@foto.png https://api.example.com/api/v1/files
```

- Field opsional `visibility` (`private` default, `public` butuh `files.publish`) harus
  dikirim **sebelum** field `file`. Hanya satu `file`, tanpa field lain.
- `GET /files` daftar file sendiri (paginasi, terbaru dulu); `files.manage` melihat semua
  file atau file satu user lewat `?owner_id=`.
- `GET /files/{id}` metadata (`url` terisi untuk file publik), `GET /files/{id}/download`
  (local: stream attachment; S3: 302 ke presigned URL), `DELETE /files/{id}`.
  Akses: pemilik atau `files.manage`.

Upload di route sendiri dengan aturan berbeda:

```rust
use rustrest::storage::UploadPolicy;

async fn avatar(
    Extension(ctx): Extension<Ctx>,
    actor: AuthUser,
    payload: axum::extract::Multipart,
) -> AppResult<Response> {
    let policy = UploadPolicy::images().max_bytes(2 * 1024 * 1024).public();
    let file = ctx.files.store_multipart(payload, &policy, &actor).await?;
    Ok(response::ok("OK", ctx.files.to_response(file)))
}
```

Route upload sendiri juga butuh batas body yang lebih besar dari default 64 KiB:
`post(avatar.layer(axum::extract::DefaultBodyLimit::max(3 * 1024 * 1024)))`.

Jaminan yang selalu berlaku:

- Tipe ditentukan dari isi file (magic bytes), bukan header/ekstensi client. Hanya
  jpeg, png, webp, gif, pdf yang dikenali; SVG/HTML selalu ditolak (415).
- Batas ukuran dicek selama streaming (413), `min(policy, UPLOAD_MAX_BYTES)`; upload
  yang gagal di tengah dibatalkan tanpa menyisakan objek.
- Upload yang macet (client tidak mengirim data selama `UPLOAD_IDLE_TIMEOUT_SECS`)
  dibatalkan.
- `/storage/public/*` tidak terkena rate limit global (halaman dengan banyak gambar);
  semua route lain tetap dibatasi.
- Key dibuat server: `public|private/YYYY/MM/<uuid>.<ext>`. Nama asli hanya untuk
  `Content-Disposition`. Visibility tidak bisa diubah setelah upload.

### Menyiapkan S3

1. Bucket privat (Block Public Access aktif), kecuali bila memakai file publik:
   izinkan bucket policy lalu pasang `deploy/s3-public-read-policy.json`
   (ganti `NAMA-BUCKET`). Hanya prefix `public/*` yang terbaca publik.
2. IAM user/role aplikasi: `s3:PutObject`, `s3:GetObject`, `s3:DeleteObject`,
   `s3:ListBucket`, `s3:AbortMultipartUpload`, `s3:ListMultipartUploadParts` pada bucket itu.
3. Env: `STORAGE_DRIVER=s3`, `S3_BUCKET`, `S3_REGION`, `AWS_ACCESS_KEY_ID`,
   `AWS_SECRET_ACCESS_KEY`, `STORAGE_PUBLIC_BASE_URL=https://<bucket>.s3.<region>.amazonaws.com`
   (atau URL CloudFront).
4. CORS bucket bila frontend (SPA) mengunduh lewat `fetch`: `GET /files/{id}/download`
   membalas 302 ke presigned URL di domain bucket, jadi bucket harus mengizinkan origin
   frontend. Contoh (S3 console → Permissions → CORS):
   ```json
   [{ "AllowedOrigins": ["https://app.example.com"], "AllowedMethods": ["GET"],
      "AllowedHeaders": [], "ExposeHeaders": ["Content-Disposition"], "MaxAgeSeconds": 3600 }]
   ```
   Browser membuang header `Authorization` saat redirect lintas origin, jadi presigned
   URL tetap valid. Untuk driver local, nama file dibaca dari `Content-Disposition`
   (sudah diekspos lewat CORS aplikasi).
5. Uji sekali di bucket staging sebelum production: upload privat lalu unduh (harus
   redirect 302 dan file terunduh sebagai attachment), upload publik lalu buka `url`
   tanpa token, hapus lalu pastikan objek hilang dari bucket.

## Environment

| Variabel | Default | Keterangan |
|---|---|---|
| `APP_ENV` | `development` | memuat `.env.<env>` |
| `DATABASE_URL` | wajib | user DML aplikasi |
| `MIGRATION_DATABASE_URL` | `DATABASE_URL` | user owner schema untuk `migrate` |
| `RUN_MIGRATIONS` | `true` di development | bila `false`, menolak start selama ada migration pending |
| `JWT_SECRET` | wajib, ≥ 32 karakter | |
| `JWT_TTL_MINUTES` | `60` | harus > 0 |
| `AUTH_REGISTRATION` | `true` | `false` → `POST /auth/register` tidak dipasang (akun dibuat admin) |
| `CORS_ALLOWED_ORIGINS` | kosong | daftar eksplisit, `*` ditolak |
| `HOST` / `PORT` | `127.0.0.1` / `8080` | alamat listen |
| `RATE_LIMIT_PER_SECOND` / `_BURST` | `10` / `30` | global per IP; lewat batas → 429 JSON + `Retry-After` |
| `AUTH_RATE_LIMIT_PER_MINUTE` / `_BURST` | `10` / `5` | register/login |
| `UPLOAD_RATE_LIMIT_PER_MINUTE` / `_BURST` | `30` / `10` | `POST /files` |
| `TRUSTED_PROXIES` | `127.0.0.1,::1` | IP yang boleh mengirim `X-Real-IP` |
| `SUPERADMIN_EMAIL` / `_PASSWORD` / `_NAME` | kosong | akun super-admin dibuat saat start bila email belum terdaftar; akun yang sudah ada tidak pernah diubah atau dipromosikan |
| `STORAGE_DRIVER` | `local` | `local` \| `s3` |
| `STORAGE_LOCAL_ROOT` | `./storage` | di luar direktori yang disajikan web server |
| `STORAGE_PUBLIC_BASE_URL` | `/storage` (local), wajib (s3) | set absolut bila frontend beda origin |
| `S3_BUCKET` / `S3_REGION` / `S3_ENDPOINT` | — / `us-east-1` / — | endpoint hanya untuk MinIO/R2 (path-style) |
| `UPLOAD_MAX_BYTES` | `10485760` | samakan dengan batas body proxy untuk `/api/v1/files` |
| `UPLOAD_ALLOWED` | `images,documents` | tipe untuk route bawaan |
| `DOWNLOAD_URL_TTL_SECS` | `300` | presigned URL S3 |
| `UPLOAD_IDLE_TIMEOUT_SECS` | `30` | upload dibatalkan bila client diam selama ini |

## Memakai dengan AI agent

Repo framework menyertakan aturan dan skill agar AI agent menulis kode sesuai pola rustrest:

| File | Untuk |
|---|---|
| `AGENTS.md` | aturan proyek, dibaca Codex, Cursor, Copilot, dan agent lain |
| `CLAUDE.md` | Claude Code; memuat `AGENTS.md` (`@AGENTS.md`) |
| `.claude/skills/rustrest-feature` | `/rustrest-feature`: modul CRUD baru end-to-end |
| `.claude/skills/rustrest-migration` | `/rustrest-migration`: migration, seed permission, cache `.sqlx/` |
| `.claude/skills/rustrest-endpoint` | `/rustrest-endpoint`: endpoint, guard, filter, upload |
| `.claude/agents/rustrest-reviewer.md` | subagent review diff terhadap aturan keamanan & kontrak |
| `.claude/settings.json` | izin `cargo`/`scripts` tanpa prompt, blokir baca `.env` production |

Di proyek aplikasi sendiri: salin `AGENTS.md`, `CLAUDE.md`, dan `.claude/` ke root repo,
lalu sesuaikan path `apps/api/...` dan nama binary `backend-rust` dengan struktur proyek Anda.

## Versi

Masih 0.x: API bisa berubah. Tandai rilis dengan tag `vX.Y.Z` dan catat perubahan
yang memutus kompatibilitas di pesan tag.
