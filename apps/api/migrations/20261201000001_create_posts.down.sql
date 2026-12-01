DELETE FROM permissions WHERE name IN ('posts.view', 'posts.create', 'posts.manage');
DROP TABLE IF EXISTS posts;
