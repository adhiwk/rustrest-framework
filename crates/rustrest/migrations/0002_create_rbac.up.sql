-- RBAC mengikuti skema spatie/laravel-permission.
-- Bedanya: tabel polimorfik model_has_roles/model_has_permissions diganti
-- user_has_roles/user_has_permissions dengan foreign key asli ke users,
-- karena hanya User yang memegang role/permission (integritas dijaga DB).
-- guard_name & teams tidak dipakai (API ini hanya punya satu guard).

CREATE TABLE permissions (
    id         BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name       VARCHAR(100) NOT NULL,
    created_at TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ  NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX permissions_name_key ON permissions (name);

CREATE TABLE roles (
    id         BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name       VARCHAR(100) NOT NULL,
    created_at TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ  NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX roles_name_key ON roles (name);

CREATE TABLE role_has_permissions (
    permission_id BIGINT NOT NULL REFERENCES permissions (id) ON DELETE CASCADE,
    role_id       BIGINT NOT NULL REFERENCES roles (id) ON DELETE CASCADE,
    PRIMARY KEY (permission_id, role_id)
);
CREATE INDEX role_has_permissions_role_id_idx ON role_has_permissions (role_id);

CREATE TABLE user_has_roles (
    role_id BIGINT NOT NULL REFERENCES roles (id) ON DELETE CASCADE,
    user_id UUID   NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, role_id)
);
CREATE INDEX user_has_roles_role_id_idx ON user_has_roles (role_id);

CREATE TABLE user_has_permissions (
    permission_id BIGINT NOT NULL REFERENCES permissions (id) ON DELETE CASCADE,
    user_id       UUID   NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, permission_id)
);
CREATE INDEX user_has_permissions_permission_id_idx ON user_has_permissions (permission_id);

-- Seed permission & role bawaan framework. Permission milik aplikasi
-- (mis. posts.*) di-seed oleh migration aplikasi.
INSERT INTO permissions (name) VALUES
    ('users.view'), ('roles.manage'),
    ('files.upload'), ('files.publish'), ('files.manage');

INSERT INTO roles (name) VALUES ('super-admin'), ('admin'), ('user');

INSERT INTO role_has_permissions (role_id, permission_id)
SELECT r.id, p.id FROM roles r JOIN permissions p ON
    (r.name = 'admin' AND p.name IN ('users.view', 'roles.manage', 'files.upload', 'files.publish', 'files.manage'))
 OR (r.name = 'user'  AND p.name IN ('files.upload'));
