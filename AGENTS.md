# AGENTS.md — aturan untuk AI agent di repo rustrest

Berlaku untuk semua agent (Claude Code, Codex, Cursor, Copilot, dll.). Dokumentasi
lengkap: `README.md` (repo) dan `crates/rustrest/README.md` (memakai framework).

## Peta repo

- `crates/rustrest/` — framework. Ubah hanya bila tugasnya memang mengubah framework.
- `apps/api/` — aplikasi contoh (domain `posts`). **Pola acuan** untuk fitur baru.
- `apps/api/migrations/` — migration aplikasi (`_sqlx_migrations`).
  `crates/rustrest/migrations/` — migration framework (`_rustrest_migrations`), dijalankan lebih dulu.
- `.sqlx/` — cache query sqlx, **di-commit**. Wajib diperbarui setelah query/migration berubah.

## Perintah

```bash
cargo run -p backend-rust                 # server dev (migration otomatis di development)
cargo run -p backend-rust -- migrate      # terapkan migration lalu keluar
cargo test --workspace                    # butuh DATABASE_URL di .env.development
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
./scripts/sqlx-prepare.sh                 # perbarui .sqlx/ (DB dev harus sudah ter-migrate)
./scripts/check-features.sh               # wajib setelah mengubah Cargo feature framework
SQLX_OFFLINE=true cargo build             # build tanpa DB (seperti CI)
```

Sebelum menyatakan selesai: `fmt --check`, `clippy -D warnings`, dan `cargo test --workspace` lolos.

## Arsitektur per fitur (wajib diikuti)

```
<fitur>/mod.rs      routes() -> axum::Router + guard; re-export Service
<fitur>/domain.rs   struct entitas (baris DB)
<fitur>/dto.rs      Request (Deserialize + Validate + deny_unknown_fields) & Response (Serialize)
<fitur>/handler.rs  tipis: ekstrak → into_valid() → service → response::*
<fitur>/service.rs  aturan bisnis & otorisasi berbasis data (actor.can(..))
<fitur>/repo.rs     hanya SQL lewat sqlx::query!/query_as!
```

Rakit di `main.rs`: `.state(|ctx| X::new(ctx.pool.clone()))` lalu `.routes(x::routes())`
(dipasang di `/api/v1`). Handler mengambil state lewat `Extension<XService>`.

## Aturan keras

1. **Extractor dari `rustrest::prelude`** (`Json`, `Path`, `Query`), bukan `axum::extract::*`,
   agar error parsing tetap format JSON framework.
2. **Respons hanya lewat** `response::ok`, `response::success(StatusCode::CREATED, ..)`,
   `response::paginated`, `response::no_content`. Error hanya lewat `AppError::*`;
   jangan membangun JSON error sendiri. Detail internal → `AppError::Internal` (hanya ke log).
3. **SQL hanya makro** `sqlx::query!`/`query_as!`/`query_scalar!` dengan bind parameter.
   Dilarang `format!` ke SQL, `raw_sql`, atau `AssertSqlSafe` dengan input user.
   Sort/filter dinamis lewat whitelist `match` ke query literal.
4. **Validasi di DTO**: `#[serde(deny_unknown_fields)]`, `validator::Validate` dengan pesan
   bahasa Indonesia, `impl ValidatedRequest` (trim di `normalize`), teks satu baris pakai
   `custom(function = "plain_text")`, HTML yang diizinkan disanitasi `ammonia::clean`.
   Handler selalu memanggil `body.into_valid()?` / `page.into_valid()?`.
5. **Otorisasi**: permission statis → `guard::permission("x.view|x.manage")` di `routes()`;
   aturan berbasis data (pemilik ATAU `x.manage`) → di service dengan `actor.can(..)`.
   Pakai `can`/`can_any` (meloloskan super-admin), bukan `has_permission_to`, kecuali
   memang ingin super-admin tidak lolos. Setiap route tulis wajib terlindungi.
6. **Permission** dinamai `<domain>.<aksi>` (`view`, `create`, `manage`) dan di-seed di
   migration aplikasi yang membuat tabelnya, termasuk `role_has_permissions` untuk `admin`/`user`.
7. **Migration** selalu reversible (`sqlx migrate add -r`), file `.down.sql` membatalkan
   semua isi `.up.sql` (termasuk permission). Jangan mengedit migration yang sudah dirilis;
   buat migration baru. Jangan menyentuh migration framework dari aplikasi.
8. **Jangan hapus user** dari kode aplikasi (nonaktifkan). FK ke `users` boleh `ON DELETE CASCADE`.
   Tambahkan index untuk setiap kolom FK dan pola `ORDER BY` yang dipakai list.
9. **Upload** hanya lewat `ctx.files.store_multipart(payload, &UploadPolicy::.., &actor)`;
   jangan menulis file sendiri. Route upload butuh `DefaultBodyLimit::max(..)`.
10. **Secret**: jangan commit `.env*` (kecuali `.env.example`), jangan log password/token.
    Variabel env baru → tambahkan ke `.env.example` dan tabel Environment di README framework.
11. **Framework**: perubahan di `crates/rustrest` harus aditif terhadap Cargo feature
    (lihat "Menambah feature baru" di README framework) dan diikuti test di `crates/rustrest/tests/`.

## Gaya

- Bahasa pesan user-facing & dokumentasi: Indonesia. Identifier: Inggris.
- Ikuti `apps/api/src/posts/` sebelum menemukan pola baru. Jangan tambahkan dependency
  bila crate di `[workspace.dependencies]` sudah cukup; dependency baru masuk ke workspace dulu.
- Komentar menjelaskan *mengapa*, bukan *apa*.
