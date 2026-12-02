//! E2E route file: upload, metadata, unduh, hapus, file publik.

mod common;

use std::path::PathBuf;

use actix_multipart::test::{TestFormField, create_form_data_payload_and_headers_from_fields};
use actix_web::{
    App,
    dev::{Service, ServiceResponse},
    http::{StatusCode, header},
    test, web,
};
use bytes::Bytes;
use rustrest::{
    Ctx, Server,
    auth::dto::LoginRequest,
    storage::{Storage, StorageConfig, StorageDriver},
};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, b'I', b'H', b'D', b'R', 0, 0, 0,
    1,
];

fn png(len: usize) -> Vec<u8> {
    let mut v = PNG.to_vec();
    v.resize(len.max(PNG.len()), 7);
    v
}

struct Resp {
    status: StatusCode,
    headers: header::HeaderMap,
    body: Bytes,
}

impl Resp {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

async fn send<S, B>(app: &S, req: test::TestRequest) -> Resp
where
    S: Service<actix_http::Request, Response = ServiceResponse<B>, Error = actix_web::Error>,
    B: actix_web::body::MessageBody,
{
    let req = req
        .peer_addr("203.0.113.9:5000".parse().unwrap())
        .to_request();
    match test::try_call_service(app, req).await {
        Ok(res) => {
            let status = res.status();
            let headers = res.headers().clone();
            let body = test::read_body(res).await;
            Resp {
                status,
                headers,
                body,
            }
        }
        Err(e) => {
            let res = e.error_response();
            Resp {
                status: res.status(),
                headers: res.headers().clone(),
                body: Bytes::new(),
            }
        }
    }
}

fn upload(token: &str, fields: Vec<TestFormField<'static>>) -> test::TestRequest {
    let (body, headers) = create_form_data_payload_and_headers_from_fields(fields);
    let mut req = test::TestRequest::post()
        .uri("/api/v1/files")
        .insert_header((header::AUTHORIZATION, format!("Bearer {token}")))
        .set_payload(body);
    for (k, v) in headers.iter() {
        req = req.insert_header((k.clone(), v.clone()));
    }
    req
}

fn file_field(data: Vec<u8>) -> TestFormField<'static> {
    TestFormField::new("file", data).filename("foto saya.png")
}

fn get(token: &str, uri: &str) -> test::TestRequest {
    test::TestRequest::get()
        .uri(uri)
        .insert_header((header::AUTHORIZATION, format!("Bearer {token}")))
}

async fn user(ctx: &Ctx, pool: &PgPool, email: &str, perms: &[&str]) -> (Uuid, String) {
    let req = rustrest::auth::dto::RegisterRequest {
        email: email.into(),
        name: "Uji".into(),
        password: "password123".into(),
    };
    let u = ctx.auth.register(req).await.unwrap();
    for p in perms {
        sqlx::query(
            "INSERT INTO user_has_permissions (user_id, permission_id)
             SELECT $1, id FROM permissions WHERE name = $2",
        )
        .bind(u.id)
        .bind(*p)
        .execute(pool)
        .await
        .unwrap();
    }
    let token = ctx
        .auth
        .login(LoginRequest {
            email: email.into(),
            password: "password123".into(),
        })
        .await
        .unwrap()
        .access_token;
    (u.id, token)
}

async fn object_keys(ctx: &Ctx) -> Vec<String> {
    ctx.storage.list_keys("").await.unwrap()
}

async fn file_rows(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM files")
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Siapkan DB terisolasi + migration + app dengan storage yang diberikan.
macro_rules! setup {
    ($db:ident, $ctx:ident, $app:ident, $storage:expr) => {
        let Some($db) = common::TestDb::new().await else {
            return;
        };
        rustrest::db::migrate(&$db.pool, &sqlx::migrate::Migrator::DEFAULT)
            .await
            .unwrap();
        let $ctx = web::Data::new(Ctx::new($db.pool.clone(), common::config(), $storage));
        let mounted = Server::new().prepare($ctx.clone());
        let $app = test::init_service(App::new().configure(|c| mounted.configure(c))).await;
    };
}

fn mem() -> Storage {
    Storage::in_memory("https://cdn.example.com", 64 * 1024)
}

#[actix_web::test]
async fn upload_png_returns_201_with_metadata() {
    setup!(db, ctx, app, mem());
    let (uid, t) = user(&ctx, &db.pool, "a@example.com", &["files.upload"]).await;

    let r = send(&app, upload(&t, vec![file_field(png(3000))])).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let d = &r.json()["data"];
    assert_eq!(d["mime"], "image/png");
    assert_eq!(d["size_bytes"], 3000);
    assert_eq!(d["visibility"], "private");
    assert_eq!(d["original_name"], "foto saya.png");
    assert_eq!(d["owner_id"], uid.to_string());
    assert!(d["url"].is_null());
    assert!(d.get("key").is_none());
    assert_eq!(object_keys(&ctx).await.len(), 1);

    db.drop().await;
}

#[actix_web::test]
async fn upload_requires_files_upload_permission() {
    setup!(db, ctx, app, mem());
    let (uid, t) = user(&ctx, &db.pool, "a@example.com", &[]).await;
    // Role bawaan `user` memegang files.upload; cabut agar user tanpa izin sama sekali.
    sqlx::query("DELETE FROM user_has_roles WHERE user_id = $1")
        .bind(uid)
        .execute(&db.pool)
        .await
        .unwrap();
    let r = send(&app, upload(&t, vec![file_field(png(100))])).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    db.drop().await;
}

#[actix_web::test]
async fn upload_public_requires_files_publish() {
    setup!(db, ctx, app, mem());
    let (_, t) = user(&ctx, &db.pool, "a@example.com", &["files.upload"]).await;
    let fields = || {
        vec![
            TestFormField::new("visibility", "public"),
            file_field(png(100)),
        ]
    };
    let r = send(&app, upload(&t, fields())).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert!(object_keys(&ctx).await.is_empty());

    let (_, t2) = user(
        &ctx,
        &db.pool,
        "b@example.com",
        &["files.upload", "files.publish"],
    )
    .await;
    let r = send(&app, upload(&t2, fields())).await;
    assert_eq!(r.status, StatusCode::CREATED);
    let d = &r.json()["data"];
    assert_eq!(d["visibility"], "public");
    let url = d["url"].as_str().unwrap();
    assert!(url.starts_with("https://cdn.example.com/public/"), "{url}");
    assert!(url.ends_with(".png"));

    db.drop().await;
}

#[actix_web::test]
async fn malformed_multipart_is_400_and_leaves_nothing() {
    setup!(db, ctx, app, mem());
    let (_, t) = user(&ctx, &db.pool, "a@example.com", &["files.upload"]).await;

    let cases = vec![
        vec![TestFormField::new("other", "x")],
        vec![file_field(png(100)), file_field(png(100))],
        vec![file_field(vec![])],
        vec![
            file_field(png(100)),
            TestFormField::new("visibility", "public"),
        ],
        vec![
            TestFormField::new("visibility", "rahasia"),
            file_field(png(100)),
        ],
    ];
    for fields in cases {
        let r = send(&app, upload(&t, fields)).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST);
    }
    let r = send(
        &app,
        test::TestRequest::post()
            .uri("/api/v1/files")
            .insert_header((header::AUTHORIZATION, format!("Bearer {t}")))
            .insert_header((header::CONTENT_TYPE, "application/json"))
            .set_payload("{}"),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert!(object_keys(&ctx).await.is_empty());
    assert_eq!(file_rows(&db.pool).await, 0);

    db.drop().await;
}

#[actix_web::test]
async fn fake_png_415_and_too_large_413() {
    setup!(db, ctx, app, mem());
    let (_, t) = user(&ctx, &db.pool, "a@example.com", &["files.upload"]).await;

    let r = send(
        &app,
        upload(&t, vec![file_field(b"<html>hai</html>".to_vec())]),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let r = send(&app, upload(&t, vec![file_field(png(100 * 1024))])).await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert!(object_keys(&ctx).await.is_empty());
    assert_eq!(file_rows(&db.pool).await, 0);

    db.drop().await;
}

#[actix_web::test]
async fn access_rules_owner_other_manage() {
    setup!(db, ctx, app, mem());
    let (_, owner) = user(&ctx, &db.pool, "a@example.com", &["files.upload"]).await;
    let (_, other) = user(&ctx, &db.pool, "b@example.com", &["files.upload"]).await;
    let (_, manager) = user(&ctx, &db.pool, "m@example.com", &["files.manage"]).await;

    let id = send(&app, upload(&owner, vec![file_field(png(500))]))
        .await
        .json()["data"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let meta = format!("/api/v1/files/{id}");
    let dl = format!("/api/v1/files/{id}/download");

    assert_eq!(send(&app, get(&owner, &meta)).await.status, StatusCode::OK);
    assert_eq!(
        send(&app, get(&other, &meta)).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(&app, get(&other, &dl)).await.status,
        StatusCode::FORBIDDEN
    );
    let del = test::TestRequest::delete()
        .uri(&meta)
        .insert_header((header::AUTHORIZATION, format!("Bearer {other}")));
    assert_eq!(send(&app, del).await.status, StatusCode::FORBIDDEN);
    assert_eq!(
        send(&app, get(&manager, &meta)).await.status,
        StatusCode::OK
    );

    let r = send(&app, get(&owner, &dl)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body.len(), 500);
    assert_eq!(r.headers.get(header::CONTENT_TYPE).unwrap(), "image/png");
    assert!(
        r.headers
            .get(header::CONTENT_DISPOSITION)
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("attachment;")
    );
    assert_eq!(
        r.headers.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
        "nosniff"
    );

    let missing = format!("/api/v1/files/{}", Uuid::new_v4());
    assert_eq!(
        send(&app, get(&owner, &missing)).await.status,
        StatusCode::NOT_FOUND
    );

    db.drop().await;
}

#[actix_web::test]
async fn owner_deleted_only_manage_can_access() {
    setup!(db, ctx, app, mem());
    let (owner_id, owner) = user(&ctx, &db.pool, "a@example.com", &["files.upload"]).await;
    let (_, other) = user(&ctx, &db.pool, "b@example.com", &["files.upload"]).await;
    let (_, manager) = user(&ctx, &db.pool, "m@example.com", &["files.manage"]).await;
    let id = send(&app, upload(&owner, vec![file_field(png(500))]))
        .await
        .json()["data"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(owner_id)
        .execute(&db.pool)
        .await
        .unwrap();
    let meta = format!("/api/v1/files/{id}");
    assert_eq!(
        send(&app, get(&other, &meta)).await.status,
        StatusCode::FORBIDDEN
    );
    let r = send(&app, get(&manager, &meta)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.json()["data"]["owner_id"].is_null());

    db.drop().await;
}

#[actix_web::test]
async fn delete_removes_row_and_object() {
    setup!(db, ctx, app, mem());
    let (_, t) = user(&ctx, &db.pool, "a@example.com", &["files.upload"]).await;
    let id = send(&app, upload(&t, vec![file_field(png(500))]))
        .await
        .json()["data"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let meta = format!("/api/v1/files/{id}");
    let del = test::TestRequest::delete()
        .uri(&meta)
        .insert_header((header::AUTHORIZATION, format!("Bearer {t}")));
    assert_eq!(send(&app, del).await.status, StatusCode::NO_CONTENT);
    assert_eq!(
        send(&app, get(&t, &meta)).await.status,
        StatusCode::NOT_FOUND
    );
    assert!(object_keys(&ctx).await.is_empty());
    assert_eq!(file_rows(&db.pool).await, 0);

    db.drop().await;
}

fn local_storage() -> (Storage, PathBuf) {
    let root = std::env::temp_dir().join(format!("rustrest-test-{}", Uuid::new_v4()));
    let cfg = StorageConfig {
        driver: StorageDriver::Local { root: root.clone() },
        public_base_url: "/storage".into(),
        upload_max_bytes: 64 * 1024,
        download_url_ttl: std::time::Duration::from_secs(300),
        upload_idle_timeout: std::time::Duration::from_secs(30),
    };
    (Storage::from_config(&cfg).unwrap(), root)
}

#[actix_web::test]
async fn public_route_serves_public_file_without_token() {
    let (storage, root) = local_storage();
    setup!(db, ctx, app, storage);
    let (_, t) = user(
        &ctx,
        &db.pool,
        "a@example.com",
        &["files.upload", "files.publish"],
    )
    .await;
    let fields = vec![
        TestFormField::new("visibility", "public"),
        file_field(png(800)),
    ];
    let url = send(&app, upload(&t, fields)).await.json()["data"]["url"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(url.starts_with("/storage/public/"), "{url}");

    let r = send(&app, test::TestRequest::get().uri(&url)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body.len(), 800);
    assert_eq!(r.headers.get(header::CONTENT_TYPE).unwrap(), "image/png");
    assert_eq!(
        r.headers.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
        "nosniff"
    );
    assert_eq!(
        r.headers.get(header::CACHE_CONTROL).unwrap(),
        "public, max-age=31536000, immutable"
    );

    db.drop().await;
    std::fs::remove_dir_all(root).ok();
}

#[actix_web::test]
async fn public_route_rejects_traversal_private_and_bad_ext() {
    let (storage, root) = local_storage();
    setup!(db, ctx, app, storage);
    let (_, t) = user(&ctx, &db.pool, "a@example.com", &["files.upload"]).await;
    // file privat: tidak boleh bisa diambil lewat route publik
    send(&app, upload(&t, vec![file_field(png(800))])).await;
    let private_key = object_keys(&ctx).await.pop().unwrap();
    let (_, yyyy_mm_name) = private_key.split_once('/').unwrap();

    let id = Uuid::new_v4();
    for uri in [
        format!("/storage/public/{yyyy_mm_name}"),
        format!("/storage/{private_key}"),
        "/storage/public/2026/12/..%2f..%2fetc%2fpasswd".to_string(),
        format!("/storage/public/2026/12/{id}.svg"),
        "/storage/public/2026/12/bukan-uuid.png".to_string(),
        format!("/storage/public/26/12/{id}.png"),
        format!(
            "/storage/public/2026/12/{}.png",
            id.to_string().to_uppercase()
        ),
    ] {
        let r = send(&app, test::TestRequest::get().uri(&uri)).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{uri}");
    }

    db.drop().await;
    std::fs::remove_dir_all(root).ok();
}

#[actix_web::test]
async fn builtin_route_limit_follows_global_upload_max_above_10mib() {
    // UPLOAD_MAX_BYTES 12 MiB: file 11 MiB harus diterima route bawaan.
    setup!(
        db,
        ctx,
        app,
        Storage::in_memory("/storage", 12 * 1024 * 1024)
    );
    let (_, t) = user(&ctx, &db.pool, "a@example.com", &["files.upload"]).await;
    let r = send(&app, upload(&t, vec![file_field(png(11 * 1024 * 1024))])).await;
    assert_eq!(r.status, StatusCode::CREATED);
    db.drop().await;
}

#[actix_web::test]
async fn public_files_are_not_throttled_by_global_limiter() {
    // Halaman dengan banyak <img> tidak boleh kena 429; route API tetap dibatasi.
    let (storage, root) = local_storage();
    setup!(db, ctx, app, storage);
    let (_, t) = user(
        &ctx,
        &db.pool,
        "a@example.com",
        &["files.upload", "files.publish"],
    )
    .await;
    let fields = vec![
        TestFormField::new("visibility", "public"),
        file_field(png(100)),
    ];
    let url = send(&app, upload(&t, fields)).await.json()["data"]["url"]
        .as_str()
        .unwrap()
        .to_string();

    let n = ctx.config.rate_limit_burst as usize + 10;
    for _ in 0..n {
        let r = send(&app, test::TestRequest::get().uri(&url)).await;
        assert_eq!(r.status, StatusCode::OK);
    }
    let mut throttled = false;
    for _ in 0..n {
        throttled |= send(&app, test::TestRequest::get().uri("/health"))
            .await
            .status
            == StatusCode::TOO_MANY_REQUESTS;
    }
    assert!(throttled, "route API harus tetap kena rate limit global");

    db.drop().await;
    std::fs::remove_dir_all(root).ok();
}

#[actix_web::test]
async fn list_shows_own_files_and_manage_sees_all() {
    setup!(db, ctx, app, mem());
    let (a_id, a) = user(&ctx, &db.pool, "a@example.com", &["files.upload"]).await;
    let (_, b) = user(&ctx, &db.pool, "b@example.com", &["files.upload"]).await;
    let (_, manager) = user(&ctx, &db.pool, "m@example.com", &["files.manage"]).await;
    for t in [&a, &a, &b] {
        let r = send(&app, upload(t, vec![file_field(png(100))])).await;
        assert_eq!(r.status, StatusCode::CREATED);
    }

    let r = send(&app, get(&a, "/api/v1/files?per_page=1")).await;
    assert_eq!(r.status, StatusCode::OK);
    let j = r.json();
    assert_eq!(j["meta"]["total"], 2);
    assert_eq!(j["data"].as_array().unwrap().len(), 1);
    assert_eq!(j["data"][0]["owner_id"], a_id.to_string());

    // Tanpa files.manage tidak bisa melihat file user lain.
    let other = format!("/api/v1/files?owner_id={a_id}");
    assert_eq!(
        send(&app, get(&b, &other)).await.status,
        StatusCode::FORBIDDEN
    );
    let own = send(&app, get(&a, &other)).await;
    assert_eq!(own.json()["meta"]["total"], 2);

    assert_eq!(
        send(&app, get(&manager, "/api/v1/files")).await.json()["meta"]["total"],
        3
    );
    assert_eq!(
        send(&app, get(&manager, &other)).await.json()["meta"]["total"],
        2
    );

    db.drop().await;
}
