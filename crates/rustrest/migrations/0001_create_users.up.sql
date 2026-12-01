-- Tabel pengguna. Email disimpan dalam lowercase (dinormalisasi di DTO).
CREATE TABLE users (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email         VARCHAR(254) NOT NULL,
    name          VARCHAR(100) NOT NULL,
    password_hash TEXT         NOT NULL,
    created_at    TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ  NOT NULL DEFAULT now()
);

-- Login mencari berdasarkan email (WHERE email = $1) dan email harus unik.
CREATE UNIQUE INDEX users_email_key ON users (email);
-- Listing admin diurutkan berdasarkan created_at.
CREATE INDEX users_created_at_idx ON users (created_at DESC);
