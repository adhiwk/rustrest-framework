---
name: rustrest-endpoint
description: Menambah atau mengubah satu endpoint/route di modul rustrest yang sudah ada — memilih guard RBAC, DTO tervalidasi, filter/paginasi, upload file, dan format respons/error yang benar. Gunakan saat diminta "tambah endpoint", "proteksi route dengan permission/role", "tambah filter/search", "endpoint upload", atau memperbaiki respons/error yang tidak seragam.
---

# Endpoint di rustrest

Baca modul tujuan dan `AGENTS.md` dulu. Semua import dari `rustrest::prelude::*`
(`Json`, `Path`, `Query`, `AuthUser`, `AppError`, `AppResult`, `PageQuery`, `guard`, `response`, `Ctx`, `ValidatedRequest`).

## Pilih proteksi

| Kebutuhan | Cara |
|---|---|
| Publik | tanpa `AuthUser`, tanpa guard |
| Harus login saja | tambah parameter `actor: AuthUser` (401 bila token tidak valid) |
| Permission statis | `get(handler.layer(guard::permission("x.view\|x.manage")))` (`\|` = OR; butuh `use axum::handler::Handler`) |
| Role | `guard::role("admin")`, `guard::role_or_permission("admin\|x.manage")` |
| Semua route satu router | `.route_layer(guard::permission("x.manage"))` |
| Bergantung data (pemilik) | di service: `actor.id == row.owner_id \|\| actor.can("x.manage")` → else `AppError::Forbidden(..)` |

`can`/`can_any` meloloskan super-admin; `has_permission_to`/`has_role` tidak. Default: `can`.
Permission baru → seed lewat skill `rustrest-migration`.

## Bentuk handler

```rust
pub async fn action(
    Extension(svc): Extension<XService>,   // state dari .state(..); Extension<Ctx> untuk layanan framework
    actor: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<XRequest>,
) -> AppResult<Response> {
    let row = svc.action(&actor, id, body.into_valid()?).await?;
    Ok(response::ok("X diperbarui", XResponse::from(row)))
}
```

Logika bisnis di service, SQL di repo. Handler tidak menyentuh `PgPool`.

## Respons & error

- Sukses: `response::ok(msg, data)` (200), `response::success(StatusCode::CREATED, msg, data)` (201),
  `response::paginated("OK", data, page.meta(total))`, `response::no_content()` (204).
- Error: `AppError::Validation | BadRequest | Unauthorized | Forbidden | NotFound | Conflict | PayloadTooLarge | UnsupportedMediaType | Internal`.
  `sqlx::Error` otomatis via `?`: unique violation → 409, FK violation → 400, pool timeout → 503.
- Pesan untuk user dalam bahasa Indonesia; detail teknis hanya lewat `AppError::Internal(detail)` (masuk log, tidak dikirim).

## Filter, sort, paginasi

```rust
#[derive(Deserialize)]
pub struct XFilter { pub status: Option<String> }

Query(page): Query<PageQuery>, Query(filter): Query<XFilter>
let page = page.into_valid()?;
svc.list(filter, &page)   // repo: LIMIT page.limit() OFFSET page.offset() + paginate(rows, count)
```

Filter opsional di SQL: `WHERE ($1::text IS NULL OR status = $1)`.
**Sort dinamis**: whitelist dengan `match` ke beberapa `query_as!` literal — jangan pernah `format!` nama kolom.
Pencarian teks: `ILIKE '%' || $1 || '%'` dengan bind parameter (escape `%`/`_` bila perlu).

## Upload di route sendiri

```rust
use rustrest::storage::UploadPolicy;

async fn avatar(Extension(ctx): Extension<Ctx>, actor: AuthUser, payload: axum::extract::Multipart)
    -> AppResult<Response> {
    let policy = UploadPolicy::images().max_bytes(2 * 1024 * 1024).public();
    let file = ctx.files.store_multipart(payload, &policy, &actor).await?;
    Ok(response::ok("OK", ctx.files.to_response(file)))
}
// route: post(avatar.layer(axum::extract::DefaultBodyLimit::max(3 * 1024 * 1024)))
```

Jangan menulis file ke disk/S3 sendiri; jangan mempercayai `Content-Type`/nama file client.

## Verifikasi

`cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `./scripts/sqlx-prepare.sh`
bila query berubah, `cargo test --workspace`. Uji manual jalur 401/403/422/404/sukses. Perbarui tabel Endpoint di `README.md`.
