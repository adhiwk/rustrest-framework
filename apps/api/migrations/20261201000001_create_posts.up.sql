CREATE TABLE posts (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    author_id  UUID         NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    title      VARCHAR(200) NOT NULL,
    body       TEXT         NOT NULL,
    created_at TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ  NOT NULL DEFAULT now()
);

-- Listing umum: ORDER BY created_at DESC.
CREATE INDEX posts_created_at_idx ON posts (created_at DESC);
-- Filter per penulis + urutan waktu; juga menutupi index untuk foreign key author_id.
CREATE INDEX posts_author_created_idx ON posts (author_id, created_at DESC);

-- Permission milik aplikasi posts.
INSERT INTO permissions (name) VALUES ('posts.view'), ('posts.create'), ('posts.manage');

INSERT INTO role_has_permissions (role_id, permission_id)
SELECT r.id, p.id FROM roles r JOIN permissions p ON
    (r.name = 'admin' AND p.name IN ('posts.view', 'posts.create', 'posts.manage'))
 OR (r.name = 'user'  AND p.name IN ('posts.view', 'posts.create'));
