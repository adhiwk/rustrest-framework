-- Versi token per user: JWT membawa `ver`; menaikkan nilai ini (logout, ganti
-- password) langsung mencabut semua token lama milik user tersebut.
ALTER TABLE users ADD COLUMN token_version INTEGER NOT NULL DEFAULT 0;

-- GET /files: file milik user, terbaru dulu (index ini juga menutupi FK owner_id).
CREATE INDEX files_owner_created_idx ON files (owner_id, created_at DESC);
DROP INDEX files_owner_id_idx;
-- Listing semua file (files.manage).
CREATE INDEX files_created_at_idx ON files (created_at DESC);
