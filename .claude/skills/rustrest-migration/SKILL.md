---
name: rustrest-migration
description: Membuat atau mengubah skema database di proyek rustrest — migration sqlx reversible, seed permission/role RBAC, menerapkan migration, dan memperbarui cache .sqlx/. Gunakan saat diminta menambah tabel/kolom/index, menambah permission baru, memperbaiki error "relation does not exist"/cache sqlx, atau saat CI gagal karena SQLX_OFFLINE.
---

# Migration & RBAC seed di rustrest

## Dua lapis migration (jangan dicampur)

| Lapis | Folder | Tabel catatan | Siapa mengubah |
|---|---|---|---|
| Framework | `crates/rustrest/migrations/` | `_rustrest_migrations` | hanya saat mengubah framework |
| Aplikasi | `apps/api/migrations/` | `_sqlx_migrations` | fitur aplikasi |

`migrate` menjalankan framework dulu, jadi migration aplikasi boleh FK ke `users`.

## Membuat migration aplikasi

```bash
sqlx migrate add -r <nama_deskriptif> --source apps/api/migrations
```

Tanpa sqlx-cli: buat manual dua file `apps/api/migrations/<YYYYMMDDHHMMSS>_<nama>.up.sql` dan `.down.sql`
dengan timestamp lebih besar dari file terakhir.

Aturan:
- **Selalu reversible**: `.down.sql` membatalkan semua isi `.up.sql` dalam urutan terbalik.
- **Jangan mengedit migration yang sudah di-merge/rilis** — checksum berubah dan `migrate` gagal di server. Buat migration baru.
- Primary key `UUID DEFAULT gen_random_uuid()`, waktu `TIMESTAMPTZ NOT NULL DEFAULT now()`.
- Index untuk setiap kolom FK dan setiap pola `WHERE`/`ORDER BY` yang dipakai list.
- Kolom baru `NOT NULL` di tabel berisi data: beri `DEFAULT` atau isi data dulu dalam migration yang sama.
- Migration dijalankan oleh `MIGRATION_DATABASE_URL` (owner schema); aplikasi berjalan sebagai user DML saja —
  jangan mengandalkan DDL saat runtime.

## Seed permission

Nama `<domain>.<aksi>`. Seed di migration yang membuat tabel domainnya:

```sql
-- up
INSERT INTO permissions (name) VALUES ('reports.view'), ('reports.manage');
INSERT INTO role_has_permissions (role_id, permission_id)
SELECT r.id, p.id FROM roles r JOIN permissions p ON
    (r.name = 'admin' AND p.name IN ('reports.view', 'reports.manage'))
 OR (r.name = 'user'  AND p.name = 'reports.view');

-- down
DELETE FROM permissions WHERE name IN ('reports.view', 'reports.manage');
```

Role bawaan: `super-admin` (bypass via `can`), `admin`, `user` (didapat saat registrasi).
Menambah permission ke tabel yang sudah ada = migration baru berisi hanya seed di atas.
Permission framework (`users.*`, `roles.manage`, `files.*`) jangan disentuh dari aplikasi.

## Menerapkan & cache query

```bash
cargo run -p backend-rust -- migrate              # terapkan
SQLX_OFFLINE=true cargo run -p backend-rust -- migrate   # bila DB baru/kosong (makro tak bisa cek ke DB tanpa tabel)
sqlx migrate revert --source apps/api/migrations  # batalkan migration aplikasi terakhir
./scripts/sqlx-prepare.sh                          # regenerasi .sqlx/ — WAJIB setelah query/migration berubah
SQLX_OFFLINE=true cargo check --workspace --all-targets  # bukti cache lengkap (seperti CI)
```

Commit folder `.sqlx/` bersama perubahan kode.

## Diagnosa cepat

| Gejala | Penyebab / solusi |
|---|---|
| `relation "x" does not exist` saat compile | migration belum diterapkan ke DB dev → `migrate` dulu |
| `no cached data for this query` / CI gagal | jalankan `./scripts/sqlx-prepare.sh`, commit `.sqlx/` |
| `migration N was previously applied but has been modified` | migration lama diedit → kembalikan isinya, buat migration baru |
| Server production menolak start, ada migration pending | jalankan `backend-rust migrate` (service `backend-rust-migrate`) sebelum restart |
| Kolom nullable terbaca sebagai `Option` padahal tidak | override di SQL: `kolom AS "kolom!"` |

## Verifikasi

Jalankan migration up → `revert` → up lagi pada DB dev untuk membuktikan `.down.sql` benar,
lalu `cargo test --workspace`.
