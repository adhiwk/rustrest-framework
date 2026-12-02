-- Akun nonaktif: tidak bisa login dan tokennya ditolak. Dipakai sebagai ganti
-- menghapus user, karena tabel aplikasi boleh punya FK ON DELETE CASCADE ke users.
ALTER TABLE users ADD COLUMN disabled_at TIMESTAMPTZ NULL;

-- Membuat akun, mereset password, dan menonaktifkan user lain.
INSERT INTO permissions (name) VALUES ('users.manage');
INSERT INTO role_has_permissions (role_id, permission_id)
SELECT r.id, p.id FROM roles r, permissions p WHERE r.name = 'admin' AND p.name = 'users.manage';
