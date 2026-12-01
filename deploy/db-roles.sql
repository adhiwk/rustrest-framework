-- Least-privilege PostgreSQL untuk backend-rust.
--
--   blkpk_owner : pemilik schema `app`; HANYA dipakai `backend-rust migrate` (DDL).
--   blkpk_app   : dipakai aplikasi; hanya SELECT/INSERT/UPDATE/DELETE.
--                 Tidak bisa CREATE/ALTER/DROP/TRUNCATE, jadi dampak SQL injection
--                 (seandainya ada) tidak sampai mengubah atau menghapus struktur DB.
--
-- Jalankan sebagai superuser, idempoten (aman dijalankan ulang):
--   sudo -u postgres psql -v db=blkpk -f deploy/db-roles.sql
-- Lalu set password secara interaktif (tidak tersimpan di history/proses):
--   sudo -u postgres psql -c '\password blkpk_owner'
--   sudo -u postgres psql -c '\password blkpk_app'

\set ON_ERROR_STOP on
\if :{?db}
\else
  \echo 'Wajib: -v db=<nama_database>'
  \quit
\endif

-- 1. Role login, tanpa hak istimewa (NOSUPERUSER NOCREATEDB NOCREATEROLE adalah default).
SELECT 'CREATE ROLE blkpk_owner LOGIN'
WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'blkpk_owner') \gexec
SELECT 'CREATE ROLE blkpk_app LOGIN'
WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'blkpk_app') \gexec

-- 2. Database (dibuat bila belum ada). Tutup akses role lain via PUBLIC.
SELECT format('CREATE DATABASE %I', :'db')
WHERE NOT EXISTS (SELECT 1 FROM pg_database WHERE datname = :'db') \gexec
REVOKE ALL ON DATABASE :"db" FROM PUBLIC;
GRANT CONNECT ON DATABASE :"db" TO blkpk_owner, blkpk_app;

\connect :"db"

-- 3. Schema khusus milik owner; schema public tidak dipakai & dikunci.
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
CREATE SCHEMA IF NOT EXISTS app AUTHORIZATION blkpk_owner;
GRANT USAGE ON SCHEMA app TO blkpk_app;

-- 4. Hak DML untuk aplikasi: tabel yang sudah ada + tabel yang nanti dibuat migration.
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA app TO blkpk_app;
GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA app TO blkpk_app;
ALTER DEFAULT PRIVILEGES FOR ROLE blkpk_owner IN SCHEMA app
    GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO blkpk_app;
ALTER DEFAULT PRIVILEGES FOR ROLE blkpk_owner IN SCHEMA app
    GRANT USAGE, SELECT ON SEQUENCES TO blkpk_app;

-- 5. Kedua role otomatis memakai schema app (migration memakai nama tabel tanpa schema).
ALTER ROLE blkpk_owner IN DATABASE :"db" SET search_path = app;
ALTER ROLE blkpk_app IN DATABASE :"db" SET search_path = app;

-- 6. Batasi dampak query liar dari aplikasi.
ALTER ROLE blkpk_app IN DATABASE :"db" SET statement_timeout = '15s';
ALTER ROLE blkpk_app IN DATABASE :"db" SET idle_in_transaction_session_timeout = '60s';

\echo 'Selesai. Set password: \\password blkpk_owner dan \\password blkpk_app'
