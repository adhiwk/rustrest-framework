-- Metadata file yang tersimpan di storage (local/S3). Isi file tidak di DB.
CREATE TABLE files (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    -- Pemilik boleh terhapus; file tetap ada dan hanya bisa diakses `files.manage`.
    owner_id      UUID         NULL REFERENCES users (id) ON DELETE SET NULL,
    driver        VARCHAR(16)  NOT NULL,
    key           TEXT         NOT NULL,
    visibility    VARCHAR(8)   NOT NULL CHECK (visibility IN ('private', 'public')),
    original_name VARCHAR(255) NOT NULL,
    mime          VARCHAR(100) NOT NULL,
    size_bytes    BIGINT       NOT NULL CHECK (size_bytes >= 0),
    created_at    TIMESTAMPTZ  NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX files_key_key ON files (key);
CREATE INDEX files_owner_id_idx ON files (owner_id);
