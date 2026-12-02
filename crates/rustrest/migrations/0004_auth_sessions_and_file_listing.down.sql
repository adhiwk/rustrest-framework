DROP INDEX IF EXISTS files_created_at_idx;
CREATE INDEX IF NOT EXISTS files_owner_id_idx ON files (owner_id);
DROP INDEX IF EXISTS files_owner_created_idx;
ALTER TABLE users DROP COLUMN IF EXISTS token_version;
