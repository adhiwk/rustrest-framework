# Desain: framework `rustrest` + modul upload file

Tanggal: 2026-12-01 · Status: diimplementasikan; rev. 3 (2026-12-03): lapisan HTTP
pindah dari Actix Web ke Axum 0.8. Alasan: middleware standar tower/tower-http, runtime
tokio biasa (state bersama, tanpa salinan per worker), test router tanpa membuka port,
dan memori menganggur lebih kecil. Kontrak HTTP (path, format respons, kode status)
tidak berubah.

## Tujuan dan alasan

Backend `backend-rust` sekarang sudah berisi fondasi yang dibutuhkan hampir setiap
API: config per environment, format respons/error, request-id, security headers,
CORS, rate limit, auth JWT + Argon2, RBAC ala Spatie, paginasi, perintah `migrate`
dengan pemisahan role DB, seeding super-admin, `/health`. Fondasi ini mau dipakai
ulang untuk proyek-proyek pemilik **dan tim**, ditambah helper upload file ke local
maupun S3.

Hasil yang dituju: proyek baru cukup menulis domain, route, dan migration-nya
sendiri. Semua hal di atas datang dari satu dependensi.

## Sasaran

- Library `rustrest` yang dipakai lewat git + tag versi (`rustrest = { git = "...", tag = "v0.1.0" }`).
- Backend sekarang menjadi aplikasi pertama yang memakainya (`apps/api`), sekaligus
  contoh dan bukti bahwa API framework layak pakai.
- Modul storage: local dan S3 (termasuk yang kompatibel S3: MinIO, R2, dll.) lewat
  satu API, dipilih lewat env.
- Upload yang aman secara default untuk dipakai tim tanpa harus paham detail keamanan.

## Bukan sasaran (untuk versi ini)

- Publikasi ke crates.io, stabilitas API semver yang ketat (masih 0.x).
- Mengganti PostgreSQL atau sqlx; mendukung database lain.
- ORM. Tetap SQL eksplisit dengan makro compile-time sqlx.
- Pengolahan gambar (resize/thumbnail), antivirus scan, upload resumable/chunked dari client.
- Google Cloud Storage / Azure. `object_store` mendukungnya, tapi belum diaktifkan
  sampai ada proyek yang butuh.
- CLI generator (`rustrest new`) / scaffolding.

## Anti-sasaran (gagal walau "jalan")

- Framework yang membuat jaminan keamanan sekarang hilang atau jadi opsional tanpa
  sengaja: bind parameter, validasi input, pemisahan role DB, rate limit login,
  anti user-enumeration.
- Upload yang memercayai nama file atau `Content-Type` dari client.
- Aplikasi harus menyalin kode framework untuk mengubah satu perilaku.

## Batasan

- Rust edition 2024, Axum 0.8 (tokio, tower-http), sqlx 0.9 (makro compile-time + cache `.sqlx/`), PostgreSQL.
- Deploy tetap systemd + reverse proxy TLS, alur `migrate` lalu `serve`.
- Tidak ada Docker di mesin dev. S3 asli tim belum bisa diakses dari sini (lihat Risiko).

## Pendekatan yang dipertimbangkan

**Bentuk framework**

| Opsi | Ringkas | Keputusan |
|---|---|---|
| A1. Workspace di repo ini: `crates/rustrest` + `apps/api` | Framework langsung diuji aplikasi nyata. Bisa dipindah ke repo sendiri nanti tanpa ubah kode. | **Dipilih** |
| A2. Repo framework terpisah sejak awal | Batas rapi, tapi setiap perubahan harus bolak-balik dua repo selama API belum stabil. | Ditolak (untuk sekarang) |
| A3. Template cargo-generate | Perbaikan framework tidak sampai ke proyek yang sudah dibuat. | Ditolak |

**Storage**

| Opsi | Ringkas | Keputusan |
|---|---|---|
| B1. crate `object_store` | Satu API untuk local/S3/GCS/Azure, ringan, matang. | **Dipilih** |
| B2. OpenDAL | Puluhan backend, lebih berat, sebagian besar tidak perlu. | Ditolak |
| B3. Trait sendiri + `aws-sdk-s3` | Kontrol penuh, tapi GCS/Azure harus ditulis sendiri. | Ditolak |

Pemilik memilih A1 + B1. Tim memakai S3.

## Struktur

```
Cargo.toml                 # [workspace] members = ["crates/rustrest", "apps/api"]
.sqlx/                     # cache query sqlx satu untuk seluruh workspace
crates/rustrest/
  migrations/              # users, rbac, files (milik framework)
  src/
    lib.rs                 # re-export API publik + `prelude`
    config.rs              # Config inti + loader .env.{APP_ENV}; app menambah config sendiri
    error.rs response.rs   # AppError, AppResult, ApiResponse, Paginated
    validation.rs          # ValidatedRequest, Valid<T>, plain_text
    pagination.rs          # PageQuery, paginate()
    db.rs                  # pool, migrator framework, ensure_migrated
    http/                  # request_id, security headers, cors, rate_limit, json/path/query config
    auth/                  # AuthService (JWT, Argon2), AuthUser extractor, route auth
    rbac/                  # repo, service, guard middleware, route RBAC
    storage/               # Storage, UploadPolicy, FileRepository, route files
    server.rs              # builder: Server::new(config).migrations(..).routes(..).run()
  tests/
apps/api/
  migrations/              # posts (milik aplikasi)
  src/main.rs              # ±30 baris: rakit Server + daftarkan route posts
  src/posts/               # domain/dto/repo/service/handler posts
```

Penamaan `rustrest`: **keputusan saya** (mengikuti domain akun super-admin). Mudah diganti sebelum v0.1.0.

## Desain inti framework

**State.** Framework punya `rustrest::Ctx` (pool, `AuthService`, `RbacService`,
`Storage`, config; satu `Arc`, murah di-clone) yang dipasang router sebagai
`Extension<Ctx>`. `AuthUser` dan guard RBAC membaca `Ctx` dari extensions request,
bukan state aplikasi, sehingga keduanya bekerja di router mana pun. Aplikasi
mendaftarkan state-nya sendiri (mis. `PostService`) lewat `Server::state`, yang
tersedia di handler sebagai `Extension<T>`.

**Server builder.** `main` aplikasi:

```rust
#[tokio::main]
async fn main() -> std::io::Result<()> {
    rustrest::Server::from_env()          // config, tracing, subcommand serve|migrate
        .migrations(&MIGRATIONS)          // migration aplikasi
        .state(|ctx| PostService::new(ctx.pool.clone()))
        .routes(posts::routes())          // axum::Router, dipasang di /api/v1
        .run()
        .await
}
```

Builder yang memasang semua middleware dengan urutan yang benar (request-id + span
tracing → security headers → `Extension<Ctx>` → CORS → batas body 64 KiB → rate limit
global), route bawaan (`/health`,
`/api/v1/auth/*`, `/api/v1/users|roles|permissions`, `/api/v1/files`), 404/405 JSON,
seeding super-admin, dan perintah `migrate`. Route bawaan bisa dimatikan per grup
(`.without(Builtin::Files)`) agar aplikasi tidak terpaksa membuka endpoint yang tidak dipakai.
`Server::router(ctx)` mengembalikan `axum::Router` lengkap yang sama, dipakai test tanpa
membuka port. Server berhenti dengan rapi pada Ctrl+C/SIGTERM (tenggang 30 detik).

**Migration dua lapis.** Migration framework (users, RBAC, files) dicatat di tabel
`_rustrest_migrations` (`Migrator::dangerous_set_table_name`), migration aplikasi di
`_sqlx_migrations`. Urutan selalu framework dulu (tabel aplikasi boleh punya FK ke
`users`). `migrate` menjalankan keduanya, `ensure_migrated` mengecek keduanya.
`sqlx migrate add/revert` dari sqlx-cli tetap berlaku untuk migration aplikasi.

**Tanpa transisi data.** Backend belum ter-deploy di mana pun (dikonfirmasi pemilik),
jadi tidak ada kode pemindahan catatan migration. Migration dipecah ulang dari awal
(framework: users, rbac, files; aplikasi: posts) dan database dev dibuat ulang.

**Config.** `rustrest::Config` berisi semua variabel inti sekarang + storage.
Aplikasi membaca variabel miliknya sendiri lewat helper `rustrest::config::{required, parse_or}`.

**Permission bawaan.** Framework men-seed `users.view`, `roles.manage`, `files.upload`,
`files.publish`, `files.manage`. Permission `posts.*` pindah ke migration aplikasi. Role `super-admin`,
`admin`, `user` tetap dari framework. Role `user` mendapat `files.upload`.

## Desain storage & upload

**Konfigurasi (env).**

```
STORAGE_DRIVER=local            # local | s3
STORAGE_LOCAL_ROOT=./storage    # di luar direktori yang disajikan web server
S3_BUCKET=...  S3_REGION=...    # kredensial dari AWS_ACCESS_KEY_ID/AWS_SECRET_ACCESS_KEY
S3_ENDPOINT=...                 # opsional: MinIO/R2/dll. (+ S3_FORCE_PATH_STYLE=true)
UPLOAD_MAX_BYTES=10485760       # batas global; policy per route boleh lebih kecil
DOWNLOAD_URL_TTL_SECS=300       # masa berlaku presigned URL S3
STORAGE_PUBLIC_BASE_URL=...     # base URL file publik; wajib untuk s3 (URL bucket/CloudFront),
                                # default untuk local: <APP_URL>/storage
```

Config divalidasi saat start (bucket wajib bila `s3`, root dibuat bila belum ada).

**API untuk kode aplikasi.**

```rust
let policy = UploadPolicy::images().max_bytes(2 * 1024 * 1024);
let file: StoredFile = ctx.storage.store_multipart(payload, &policy, &actor).await?;
let policy = policy.public();                  // default privat
ctx.storage.download(&file, &actor).await?;   // → Response (stream lokal / redirect presigned)
ctx.storage.public_url(&file);                // Some(url) hanya untuk file publik
ctx.storage.delete(file.id, &actor).await?;
```

`UploadPolicy` punya preset `images()` (jpeg, png, webp, gif) dan `documents()` (pdf),
serta `allow(&[mime])` untuk daftar sendiri. SVG, HTML, dan tipe yang bisa dieksekusi
browser tidak pernah ada di preset.

**Aturan keamanan (selalu berlaku, tidak bisa dimatikan).**

- Tipe ditentukan dari isi file (magic bytes, crate `infer`), bukan dari
  `Content-Type`/ekstensi client. Tipe di luar policy → 415.
- Ukuran dihitung saat streaming. Lewat batas → upload dibatalkan, objek parsial
  dihapus, 413. Body tidak pernah dibuffer seluruhnya di memori.
- Key objek dibuat server: `uploads/YYYY/MM/<uuid>.<ext-dari-tipe-terdeteksi>`.
  Nama asli client hanya disimpan (disanitasi, maks 255 karakter) untuk
  `Content-Disposition`, tidak pernah dipakai sebagai path.
- Unduhan local: `Content-Disposition: attachment`, `Content-Type` dari DB,
  `X-Content-Type-Options: nosniff`. Unduhan S3: redirect 302 ke presigned URL
  ber-TTL pendek dengan `response-content-disposition=attachment`.
- Konsistensi: objek ditulis dulu, lalu baris DB. Bila insert DB gagal, objek dihapus.
  Hapus: baris DB dihapus dulu (dalam transaksi), lalu objek. Kegagalan hapus objek
  hanya di-log (objek yatim lebih aman daripada baris yang menunjuk objek hilang).
- Akses file privat: pemilik file atau pemegang `files.manage` (pola sama dengan posts).

**File publik.** Untuk aset yang ditampilkan langsung (`<img src>`, avatar, gambar produk).

- Visibility ditentukan oleh kode/route pengunggah lewat policy (`.public()`), bukan
  bebas dipilih client. Route bawaan `POST /files` menerima field `visibility`
  (`private` default, `public` butuh permission `files.publish`).
- Key publik berprefiks `public/` (`public/YYYY/MM/<uuid>.<ext>`), privat `private/`.
  Visibility tidak bisa diubah setelah upload (ubah = upload ulang). Ini menghindari
  objek yang sempat terbuka di URL publik lalu "dijadikan privat".
- Preset publik hanya tipe yang aman dirender browser (jpeg, png, webp, gif, pdf).
  SVG/HTML tetap ditolak, karena file publik disajikan inline di domain kita.
- **S3:** URL = `STORAGE_PUBLIC_BASE_URL/<key>`. Bucket tetap privat secara default.
  Admin menambah bucket policy `s3:GetObject` hanya untuk `public/*` (contoh policy
  ada di dokumentasi; aplikasi tidak mengubah bucket policy). `Content-Type` diset saat
  upload agar browser merender dengan benar.
- **Local:** aplikasi menyajikan `GET /storage/public/{yyyy}/{mm}/{file}`. Path dicocokkan
  dengan pola ketat (`\d{4}/\d{2}/<uuid>\.(jpg|png|webp|gif|pdf)`), tanpa query DB,
  dengan `Content-Type` dari ekstensi, `nosniff`, `Cache-Control: public, max-age=31536000, immutable`
  (nama berbasis uuid tidak pernah berubah isi). Header `Cache-Control: no-store` global
  dikecualikan untuk route ini. Contoh konfigurasi Caddy/nginx untuk menyajikan direktori
  `public/` langsung juga disediakan sebagai opsi.
- Respons metadata (`GET /files/{id}`, hasil upload) menyertakan `url` untuk file publik.

**Tabel `files`.** `id uuid`, `owner_id uuid → users ON DELETE SET NULL`, `driver`,
`key` (unik), `visibility` (`private`|`public`), `original_name`, `mime`,
`size_bytes bigint`, `created_at`.

**Route bawaan** (`/api/v1/files`, bisa dimatikan):
`POST /` (multipart field `file`, perlu `files.upload`, policy default dari env:
`UPLOAD_ALLOWED=images,documents`), `GET /{id}` metadata, `GET /{id}/download`,
`DELETE /{id}`. Rate limit upload memakai limiter tersendiri.

**Reverse proxy.** `deploy/Caddyfile` dan `deploy/nginx.conf` sekarang membatasi body
1 MB untuk semua route, sehingga upload > 1 MB ditolak proxy. Batas dinaikkan hanya untuk
`/api/v1/files` (sesuai `UPLOAD_MAX_BYTES`), route lain tetap 1 MB.

## Pengujian

- Unit: deteksi tipe, sanitasi nama, pembentukan key, policy, semantik RBAC (sudah ada).
- Integrasi storage: driver local dan `object_store::memory::InMemory` lewat API `Storage` yang sama.
- End-to-end di DB dev: upload valid, tipe palsu (PNG berisi HTML) → 415, file terlalu
  besar → 413 tanpa objek tersisa, unduh milik orang lain → 403, hapus.
- Migrasi: DB dev dibuat ulang dari nol dengan dua lapis migration; `migrate` idempoten.
- File publik: URL bisa dibuka tanpa token; path di luar pola → 404; file privat tidak
  bisa diakses lewat route publik.
- `apps/api` lulus smoke test endpoint yang sama dengan sebelum refactor.

## Urutan kerja

1. Workspace + pindahkan kode ke `crates/rustrest` / `apps/api` tanpa ubah perilaku.
2. `Ctx` + Server builder, pisahkan migration dua lapis + transisi.
3. Modul storage + tabel `files` + route.
4. Dokumentasi: README framework (cara pakai untuk tim), README aplikasi, contoh env.

## Risiko

- **S3 asli belum teruji dari sini.** Tidak ada Docker/MinIO dan kredensial tim. Driver
  S3 diuji lewat `InMemory` + kontrak `object_store`. Perlu satu uji ke bucket staging tim
  sebelum dipakai produksi.
- API framework 0.x akan berubah saat proyek kedua memakainya; diterima.

## Diserahkan ke builder

Nama modul internal, pembagian file, pesan error, batas default kecil (nama file 255,
TTL 300 detik), bentuk persis builder selama contoh di atas tetap bisa ditulis.
