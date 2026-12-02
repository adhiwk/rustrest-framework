DELETE FROM permissions WHERE name = 'users.manage';
ALTER TABLE users DROP COLUMN IF EXISTS disabled_at;
