# rustrest

Fondasi REST API untuk proyek tim: Axum 0.8 (tokio + tower), PostgreSQL, dan sqlx 0.9. Repo ini berisi
framework `rustrest` dan `apps/api`, aplikasi contoh (domain posts) yang memakainya.

Auth JWT, RBAC ala spatie/laravel-permission, upload file (local/S3), migration dua lapis,
rate limit, dan security headers sudah terpasang. Aplikasi cukup menulis domain, route, dan
migration-nya sendiri. Panduan memakai framework di proyek lain: `crates/rustrest/README.md`.

## Struktur

Cargo workspace: framework `rustrest` + aplikasi yang memakainya.

```
crates/rustrest/         framework (lihat crates/rustrest/README.md untuk tim)
├── migrations/          users, RBAC, files (tabel _rustrest_migrations)
├── src/server.rs        Server builder: serve|migrate, middleware, route bawaan
├── src/ctx.rs           state bersama (pool, auth, rbac, users, storage, files)
├── src/auth/ rbac/ users/ storage/   fitur bawaan (dto, repo, service, handler)
├── src/welcome/         halaman perkenalan di GET / (HTML/CSS/JS ter-embed)
├── src/http/            extractor Json/Path/Query, rate limit, request ID, security headers
├── src/config.rs error.rs response.rs validation.rs pagination.rs db.rs
└── tests/               test integrasi (DB terisolasi per test)
apps/api/                aplikasi contoh: domain posts + main.rs 15 baris (binary backend-rust)
├── migrations/          posts (tabel _sqlx_migrations)
└── src/posts/
.sqlx/                   cache query sqlx (di-commit)
scripts/sqlx-prepare.sh  perbarui cache .sqlx/
scripts/check-features.sh  cek setiap kombinasi Cargo feature (lihat crates/rustrest/README.md)
deploy/                  systemd unit, Caddyfile, nginx.conf, contoh bucket policy S3
docs/superpowers/        desain & rencana implementasi
AGENTS.md                aturan untuk AI agent (Claude Code, Codex, Cursor, ...)
CLAUDE.md                memuat AGENTS.md + daftar skill Claude Code
.claude/skills/          skill: rustrest-feature, rustrest-migration, rustrest-endpoint
.claude/agents/          subagent rustrest-reviewer (review diff sebelum commit)
.claude/settings.json    izin perintah cargo/scripts, blokir baca .env production
```

Alur per fitur: `handler` → `dto::into_valid()` → `service` → `repo` → PostgreSQL.
Setiap modul fitur punya `routes() -> axum::Router` yang dirakit `Server`.

Merakit aplikasi (`apps/api/src/main.rs`):

```rust
rustrest::Server::from_env()
    .migrations(&MIGRATIONS)                                  // migration aplikasi
    .state(|ctx| posts::PostService::new(ctx.pool.clone()))  // Extension<PostService>
    .routes(posts::routes())                                 // dipasang di /api/v1
    .run()                                                   // serve | migrate
    .await
```

Grup route bawaan (`Auth`, `Users`, `Rbac`, `Files`, `Welcome`) bisa dimatikan dengan
`.without(rustrest::Builtin::..)`.

## Kontrak respons

```json
{ "status": "success", "message": "OK", "data": { }, "meta": { "page": 1, "per_page": 20, "total": 42 } }
{ "status": "error", "message": "Validasi gagal", "errors": { "email": ["format email tidak valid"] } }
```

Setiap respons membawa header `X-Request-Id`, yang sama dengan `request_id` di log server.
Error dari framework selalu berformat ini, termasuk 404 (endpoint tidak ada), 405 (method
salah), 413 (body terlalu besar), dan 429 (rate limit, dengan header `Retry-After`).

## Endpoint

| Method | Path | Akses |
|---|---|---|
| GET | `/` | publik; halaman perkenalan rustrest (`Builtin::Welcome`) |
| GET | `/health` | publik (cek database, 503 jika down) |
| POST | `/api/v1/auth/register` | publik, rate limit ketat; bisa dimatikan (`AUTH_REGISTRATION=false`) |
| POST | `/api/v1/auth/login` | publik, rate limit ketat |
| GET | `/api/v1/auth/me` | login; termasuk `roles` dan `permissions` efektif |
| PUT | `/api/v1/auth/password` `{"current_password","new_password"}` | login, rate limit ketat; mencabut semua token lama, membalas token baru |
| POST | `/api/v1/auth/logout` | login; mencabut semua token user (semua perangkat) |
| GET | `/api/v1/posts?page=&per_page=&author_id=` | `posts.view` (aplikasi contoh) |
| GET | `/api/v1/posts/{id}` | `posts.view` |
| POST | `/api/v1/posts` | `posts.create` |
| PUT/DELETE | `/api/v1/posts/{id}` | pemilik, atau `posts.manage` |
| GET | `/api/v1/users?page=&per_page=` | `users.view` |
| POST | `/api/v1/users` `{"email","name","password"}` | `users.manage`; akun baru mendapat role `user` |
| PUT | `/api/v1/users/{id}/password` `{"password"}` | `users.manage`; mencabut semua token user itu |
| PUT | `/api/v1/users/{id}/status` `{"disabled":bool}` | `users.manage`; akun nonaktif tidak bisa login dan tokennya ditolak |
| GET | `/api/v1/users/{id}/access` | `users.view` atau `roles.manage` |
| PUT | `/api/v1/users/{id}/roles` `{"roles":[..]}` | `roles.manage` (`syncRoles`) |
| PUT | `/api/v1/users/{id}/permissions` `{"permissions":[..]}` | `roles.manage` (`syncPermissions` langsung) |
| GET/POST | `/api/v1/roles` `{"name","permissions"?}` | `roles.manage` |
| GET/DELETE | `/api/v1/roles/{id}` | `roles.manage` |
| PUT | `/api/v1/roles/{id}/permissions` `{"permissions":[..]}` | `roles.manage` (`syncPermissions`) |
| GET/POST | `/api/v1/permissions` `{"name"}` | `roles.manage` |
| DELETE | `/api/v1/permissions/{id}` | `roles.manage` |
| GET | `/api/v1/files?page=&per_page=&owner_id=` | login: file sendiri; `files.manage`: semua / per owner |
| POST | `/api/v1/files` (multipart: `visibility`?, `file`) | `files.upload`; publik butuh `files.publish` |
| GET | `/api/v1/files/{id}` | pemilik atau `files.manage` |
| GET | `/api/v1/files/{id}/download` | pemilik atau `files.manage` (S3: 302 presigned) |
| DELETE | `/api/v1/files/{id}` | pemilik atau `files.manage` |
| GET | `/storage/public/{yyyy}/{mm}/{file}` | publik (driver local) |

Semua route kecuali `posts` disediakan framework. Header auth: `Authorization: Bearer <access_token>`.
Registrasi publik otomatis mendapat role `user`.

## RBAC (pola spatie/laravel-permission)

Tabel: `roles`, `permissions`, `role_has_permissions`, `user_has_roles`, `user_has_permissions`.
Tabel polimorfik `model_has_*` milik Spatie diganti tabel pivot khusus user dengan foreign key
asli, karena hanya User yang memegang role. `guard_name`, teams, dan wildcard permission tidak
diimplementasikan.

| Spatie | Di sini |
|---|---|
| `hasRole` / `hasAnyRole` / `hasAllRoles` | `AuthUser::has_role` / `has_any_role` / `has_all_roles` |
| `hasPermissionTo` (langsung ∪ via role) | `AuthUser::has_permission_to` (tanpa bypass super-admin) |
| `can` + `Gate::before` super-admin | `AuthUser::can` / `can_any` (role `super-admin` selalu lolos) |
| `syncRoles`, `syncPermissions`, `getAllPermissions` | `PUT .../roles`, `PUT .../permissions`, `GET .../access` |
| middleware `role:`, `permission:`, `role_or_permission:` | `guard::role(..)`, `guard::permission(..)`, `guard::role_or_permission(..)` |

Permission yang dicek kode framework (`users.view`, `users.manage`, `roles.manage`, `files.*`)
tidak bisa dihapus lewat API (403). Akun super-admin hanya bisa direset password-nya,
dinonaktifkan, atau diubah role super-admin-nya oleh super-admin lain. User tidak dihapus,
melainkan dinonaktifkan, karena tabel aplikasi boleh punya FK `ON DELETE CASCADE` ke `users`.

Seperti Spatie, `|` berarti OR. Contoh memproteksi route di fungsi `routes` modul fitur
(lihat `apps/api/src/posts/mod.rs`):

```rust
use axum::handler::Handler;

.route("/reports", get(report::list.layer(guard::permission("reports.view|reports.manage"))))
```

Untuk semua route dalam satu router sekaligus: `.route_layer(guard::permission("reports.manage"))`.

Untuk aturan yang bergantung pada data, gunakan `actor.can("x")` di service. Contohnya update
post: pemilik boleh mengubah post-nya sendiri, user lain butuh `posts.manage`.

**Seed bawaan**:
- Framework (`crates/rustrest/migrations/0002_create_rbac`): role `super-admin` (bypass semua
  permission), `admin` (`users.view`, `users.manage`, `roles.manage`, `files.upload`,
  `files.publish`, `files.manage`), `user` (`files.upload`).
- Aplikasi (`apps/api/migrations/..._create_posts`): `posts.view`, `posts.create`,
  `posts.manage` untuk `admin`; `posts.view`, `posts.create` untuk `user`.

**Tanpa cache, berlaku langsung:** JWT hanya berisi `sub` dan `ver` (versi token). Role,
permission, status akun, dan versi token dibaca dari DB sekali per request (satu query
terindeks) lalu disimpan di extensions request. Akibatnya perubahan role atau permission
langsung berlaku tanpa login ulang, dan tidak ada cache yang perlu di-reset.

**Aturan anti eskalasi:**
- Hanya super-admin yang boleh memberi atau mencabut role `super-admin`.
- Super-admin tidak bisa mencabut role tersebut dari akunnya sendiri.
- Role `super-admin` dan `user` tidak boleh dihapus.
- Pemegang `roles.manage` bisa memberi dirinya permission apa pun, kecuali role super-admin.
  Perlakukan permission ini setara admin penuh.

**Super-admin bawaan**: set `SUPERADMIN_EMAIL` + `SUPERADMIN_PASSWORD` (opsional
`SUPERADMIN_NAME`). Saat start, akun dibuat dengan role `super-admin` bila email belum
terdaftar. Akun yang sudah ada tidak pernah diubah atau dipromosikan (mencegah siapa pun
yang lebih dulu mendaftar dengan email itu menjadi super-admin). Idempoten.
Di production, isi lewat env file service, ganti password setelah login pertama, lalu
hapus variabelnya. Password berisi `#` harus diberi kutip di file `.env`.

## Menjalankan (development)

```bash
cp .env.example .env.development      # isi DATABASE_URL & JWT_SECRET (openssl rand -base64 48)
cargo run -p backend-rust             # di development migration dijalankan otomatis saat start
cargo test --workspace                # test DB memakai schema acak di DATABASE_URL (.env.development)
```

Log start menampilkan `server berjalan di http://127.0.0.1:8080` yang bisa langsung diklik:
buka `/` untuk halaman perkenalan, atau `/health` untuk cek database. Untuk menyimpan
file, driver default `local` menulis ke `./storage` (diabaikan git).

Migration aplikasi: `sqlx migrate add -r <nama> --source apps/api/migrations` (sqlx-cli).
`sqlx migrate revert --source apps/api/migrations` hanya menyentuh migration aplikasi;
migration framework tercatat di `_rustrest_migrations`.

Database dikosongkan? Jalankan migrate pertama memakai cache query, karena makro
tidak bisa mengecek ke database tanpa tabel:
`SQLX_OFFLINE=true cargo run -p backend-rust -- migrate`.

### Query dicek saat compile

Repository memakai `sqlx::query!` / `query_as!`: salah nama kolom, tabel, atau tipe
langsung gagal di `cargo build`, bukan saat runtime. Build tanpa database memakai cache
`.sqlx/` (di-commit). Setelah mengubah query atau menambah migration:

```bash
./scripts/sqlx-prepare.sh    # butuh DB development yang migration-nya sudah terbaru
```

Selama `DATABASE_URL` diset di shell, makro mengecek langsung ke database. Tanpa itu,
makro memakai cache. `SQLX_OFFLINE=true` memaksa pemakaian cache (cocok untuk CI): build
gagal bila ada query yang belum masuk cache.

## Production

1. **Database, least privilege**: jalankan sekali sebagai superuser.
   ```bash
   sudo -u postgres psql -v db=blkpk -f deploy/db-roles.sql
   sudo -u postgres psql -c '\password blkpk_owner'
   sudo -u postgres psql -c '\password blkpk_app'
   ```
   - `blkpk_owner` memiliki schema `app` dan hanya dipakai untuk migrasi.
   - `blkpk_app` hanya boleh `SELECT/INSERT/UPDATE/DELETE`. Tidak bisa DROP, TRUNCATE, ALTER,
     CREATE, membuat role, `COPY ... TO` file, atau membaca file server.
2. `cargo build --release`, lalu salin `target/release/backend-rust` ke `/opt/blkpk/backend-rust/`.
3. Secret (chmod 600, **bukan** di repo):
   - `/etc/blkpk/backend.env`: `DATABASE_URL` (blkpk_app), `JWT_SECRET`, dan seterusnya.
   - `/etc/blkpk/migrate.env`: `MIGRATION_DATABASE_URL` (blkpk_owner) saja.
4. systemd:
   - `deploy/backend-rust-migrate.service` (oneshot).
   - `deploy/backend-rust.service` (aplikasi; restart otomatis dan hardening).
   - Setiap deploy: `systemctl start backend-rust-migrate && systemctl restart backend-rust`.
   - Di staging/production `RUN_MIGRATIONS` default-nya `false`. Aplikasi **menolak start** jika
     masih ada migrasi yang belum diterapkan, jadi kode baru tidak pernah jalan di skema lama.
5. Storage:
   - Local: `STORAGE_LOCAL_ROOT=/var/lib/blkpk/storage` (dibuat systemd lewat `StateDirectory=`).
   - S3: lihat bagian "Menyiapkan S3" di `crates/rustrest/README.md`.
   - Batas body proxy untuk `/api/v1/files` (11 MB di Caddyfile/nginx.conf) harus ≥ `UPLOAD_MAX_BYTES`.
6. TLS lewat `deploy/Caddyfile` (sertifikat otomatis) atau `deploy/nginx.conf`.
   - Aplikasi hanya bind ke `127.0.0.1`.
   - Proxy wajib menimpa `X-Real-IP`; header itu hanya dipercaya dari IP di `TRUSTED_PROXIES`.

Perintah binary: `backend-rust` (atau `backend-rust serve`) menjalankan server (SIGTERM dari
systemd menghentikannya dengan rapi, menunggu request berjalan hingga 30 detik), sedangkan
`backend-rust migrate` menerapkan migrasi lalu keluar. `migrate` memakai `MIGRATION_DATABASE_URL`,
atau `DATABASE_URL` jika variabel itu kosong.

Konfigurasi per environment: `APP_ENV=development|staging|production` memuat
`.env.<env>`. Di production, log otomatis dalam format JSON.

## Catatan keamanan

- SQL: semua query berupa literal dengan bind parameter (sqlx 0.9 menolak SQL dinamis saat compile).
  Jangan pakai `AssertSqlSafe`/`raw_sql` dengan input user; sort/filter dinamis harus lewat whitelist.
  Sebagai pertahanan lapis kedua, aplikasi terhubung sebagai `blkpk_app` (DML saja).
- XSS: `title`/`name` menolak `<`, `>`, dan karakter kontrol; `body` disanitasi dengan `ammonia`.
  Respons JSON memakai `nosniff` dan `CSP default-src 'none'`. Halaman perkenalan di `/`
  memakai CSP sendiri (aset `'self'` + Google Fonts, tanpa `unsafe-inline`).
- Rate limit per IP: global untuk semua route, lebih ketat untuk register/login dan upload.
  `/storage/public/*` dikecualikan dari limit global agar halaman dengan banyak gambar tidak kena 429.
- Field JSON yang tidak dikenal ditolak (`deny_unknown_fields`), body dibatasi 64 KB.
- Upload: tipe dari magic bytes (SVG/HTML ditolak), ukuran dicek saat streaming, key
  dibuat server, unduhan selalu `attachment` + `nosniff`. File publik hanya di prefix `public/`.
  Upload yang macet dibatalkan setelah `UPLOAD_IDLE_TIMEOUT_SECS` (default 30 detik).
- Password di-hash dengan Argon2id. Login memakai hash dummy agar email yang tidak terdaftar
  tidak bisa dibedakan lewat waktu respons.
- CORS memakai origin eksplisit; nilai `*` ditolak saat startup.

## Lisensi

MIT, lihat `LICENSE`.
