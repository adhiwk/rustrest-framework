---
name: rustrest-feature
description: Membuat modul domain/resource baru (CRUD REST) di aplikasi rustrest — migration, permission RBAC, domain, dto, repo, service, handler, routes, dan registrasi di main.rs. Gunakan saat diminta "buat fitur/modul/resource/CRUD baru", "tambah tabel + endpoint X", atau scaffold domain seperti invoices, products, categories.
---

# Fitur domain baru di rustrest

Acuan wajib: `apps/api/src/posts/` (salin polanya, jangan menemukan pola baru) dan aturan di `AGENTS.md`.
Contoh di bawah memakai domain `invoices`; ganti nama sesuai permintaan.

## 0. Tentukan dulu (tanya user bila tidak jelas)

- Nama domain (jamak, snake_case) dan kolom-kolomnya + tipe.
- Siapa boleh apa: `view` / `create` / `manage`, dan role mana (`admin`, `user`) yang mendapatnya.
- Apakah ada kepemilikan (`owner_id` → `users`) sehingga pemilik boleh ubah/hapus miliknya.
- Filter list yang dibutuhkan (mis. `?status=`). Semua list dipaginasi.

## 1. Migration + permission

Ikuti skill `rustrest-migration`. Ringkas:

```bash
sqlx migrate add -r create_invoices --source apps/api/migrations
```

`up.sql`: tabel (`id UUID PRIMARY KEY DEFAULT gen_random_uuid()`, `created_at`/`updated_at TIMESTAMPTZ NOT NULL DEFAULT now()`),
FK ke `users (id) ON DELETE CASCADE` bila ada pemilik, index untuk FK + `ORDER BY`, lalu seed permission:

```sql
INSERT INTO permissions (name) VALUES ('invoices.view'), ('invoices.create'), ('invoices.manage');
INSERT INTO role_has_permissions (role_id, permission_id)
SELECT r.id, p.id FROM roles r JOIN permissions p ON
    (r.name = 'admin' AND p.name IN ('invoices.view', 'invoices.create', 'invoices.manage'))
 OR (r.name = 'user'  AND p.name IN ('invoices.view', 'invoices.create'));
```

`down.sql`: `DELETE FROM permissions WHERE name LIKE 'invoices.%';` (pivot ikut terhapus lewat FK) lalu `DROP TABLE`.

Terapkan: `cargo run -p backend-rust -- migrate` (bila DB kosong: awali `SQLX_OFFLINE=true`).
Makro `query!` butuh tabelnya ada di DB sebelum repo dikompilasi.

## 2. File modul `apps/api/src/invoices/`

| File | Isi |
|---|---|
| `domain.rs` | `#[derive(Debug, Clone)] pub struct Invoice { .. }` persis kolom tabel |
| `dto.rs` | `InvoiceRequest`: `Deserialize, Validate`, `#[serde(deny_unknown_fields)]`, pesan validasi Indonesia, `plain_text` untuk teks satu baris; `impl ValidatedRequest` dengan `normalize` (trim). `InvoiceResponse`: `Serialize` + `From<Invoice>`. Unit test validasi di `#[cfg(test)]`. |
| `repo.rs` | `#[derive(Clone)] InvoiceRepository { pool: PgPool }`; hanya `sqlx::query_as!`/`query!`; return `sqlx::Result<..>`; `find_by_id → Option`, `update → Option`, `delete → bool` (`rows_affected() > 0`); list memakai `rustrest::pagination::paginate(rows_fut, count_fut)` dengan filter opsional `($1::tipe IS NULL OR kolom = $1)` dan `COUNT(*) AS "count!"`. |
| `service.rs` | `#[derive(Clone)] InvoiceService { invoices: InvoiceRepository }`, `new(pool)`; return `AppResult<..>`; tidak ketemu → `AppError::NotFound("Invoice tidak ditemukan".into())`; aturan kepemilikan di fungsi `ensure_can_modify(actor, &x)` → `actor.id == x.owner_id \|\| actor.can("invoices.manage")` atau `AppError::Forbidden`. |
| `handler.rs` | Tipis. `Extension(svc): Extension<InvoiceService>`, `AuthUser`, `Path`/`Query`/`Json` dari `rustrest::prelude`. `page.into_valid()?`, `body.into_valid()?`. Balasan: `response::paginated("OK", data, page.meta(total))`, `response::ok`, `response::success(StatusCode::CREATED, "Invoice dibuat", ..)`, `response::no_content()`. |
| `mod.rs` | `mod` privat, `pub use service::InvoiceService;`, `pub fn routes() -> Router` dengan guard. |

`mod.rs` contoh:

```rust
use axum::{Router, handler::Handler, routing::get};
use rustrest::rbac::guard;

pub use service::InvoiceService;

pub fn routes() -> Router {
    let view = || guard::permission("invoices.view");
    Router::new()
        .route(
            "/invoices",
            get(handler::list.layer(view()))
                .post(handler::create.layer(guard::permission("invoices.create"))),
        )
        .route(
            "/invoices/{id}",
            get(handler::get.layer(view()))
                // Ubah/hapus: pemilik ATAU invoices.manage (dicek di service).
                .put(handler::update)
                .delete(handler::delete),
        )
}
```

Tanpa konsep pemilik: beri `.layer(guard::permission("invoices.manage"))` langsung pada put/delete.
Route tulis yang tidak dicek di service **wajib** punya guard.

## 3. Rakit di `apps/api/src/main.rs`

```rust
mod invoices;
// ...
    .state(|ctx| invoices::InvoiceService::new(ctx.pool.clone()))
    .routes(invoices::routes())
```

Dependency baru (mis. `rust_decimal`) → tambah ke `[workspace.dependencies]` di `Cargo.toml` root
lalu `x.workspace = true` di `apps/api/Cargo.toml`; aktifkan feature sqlx yang sesuai bila tipe kolom memerlukannya.

## 4. Verifikasi

```bash
./scripts/sqlx-prepare.sh          # cache .sqlx/ untuk query baru — commit hasilnya
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
SQLX_OFFLINE=true cargo check --workspace --all-targets   # memastikan cache lengkap
```

Lalu uji manual: `cargo run -p backend-rust`, login (`POST /api/v1/auth/login`), panggil endpoint
dengan `Authorization: Bearer <token>`, pastikan: 401 tanpa token, 403 tanpa permission, 422 untuk input
salah (dengan `errors` per field), 404 untuk id acak, 201/200/204 untuk jalur sukses.

## 5. Dokumentasi

Tambahkan baris endpoint ke tabel "Endpoint" di `README.md` (kolom Akses: permission yang dibutuhkan).

## Kesalahan umum

- `axum::Json`/`axum::extract::Path` dipakai → error parsing bukan JSON framework. Pakai `rustrest::prelude::*`.
- Lupa `deny_unknown_fields` atau lupa `into_valid()` di handler.
- Lupa `./scripts/sqlx-prepare.sh` → CI (`SQLX_OFFLINE=true`) gagal.
- `has_permission_to` dipakai untuk otorisasi → super-admin ditolak. Pakai `can`.
- Membalas `Json(..)` langsung → format respons tidak seragam.
