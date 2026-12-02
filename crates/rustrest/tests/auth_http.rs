//! E2E auth: pencabutan token (logout, ganti password), toggle registrasi, seed super-admin.

mod common;

use actix_web::{
    App,
    dev::{Service, ServiceResponse},
    http::{StatusCode, header},
    test, web,
};
use rustrest::{
    Ctx, Server,
    auth::dto::{LoginRequest, RegisterRequest},
    config::{Config, SuperAdminSeed},
    storage::Storage,
};
use serde_json::{Value, json};

const PEER: &str = "203.0.113.11:5000";

async fn send<S, B>(app: &S, req: test::TestRequest) -> (StatusCode, Value)
where
    S: Service<actix_http::Request, Response = ServiceResponse<B>, Error = actix_web::Error>,
    B: actix_web::body::MessageBody,
{
    let req = req.peer_addr(PEER.parse().unwrap()).to_request();
    match test::try_call_service(app, req).await {
        Ok(res) => {
            let status = res.status();
            let body = test::read_body(res).await;
            (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
        }
        Err(e) => (e.as_response_error().status_code(), Value::Null),
    }
}

fn bearer(req: test::TestRequest, token: &str) -> test::TestRequest {
    req.insert_header((header::AUTHORIZATION, format!("Bearer {token}")))
}

async fn login(ctx: &Ctx, email: &str, password: &str) -> Option<String> {
    ctx.auth
        .login(LoginRequest {
            email: email.into(),
            password: password.into(),
        })
        .await
        .ok()
        .map(|t| t.access_token)
}

async fn register(ctx: &Ctx, email: &str, password: &str) {
    ctx.auth
        .register(RegisterRequest {
            email: email.into(),
            name: "Uji".into(),
            password: password.into(),
        })
        .await
        .unwrap();
}

macro_rules! setup {
    ($db:ident, $ctx:ident, $app:ident, $config:expr) => {
        let Some($db) = common::TestDb::new().await else {
            return;
        };
        rustrest::db::migrate(&$db.pool, &sqlx::migrate::Migrator::DEFAULT)
            .await
            .unwrap();
        let $ctx = web::Data::new(Ctx::new(
            $db.pool.clone(),
            $config,
            Storage::in_memory("/storage", 1024),
        ));
        let mounted = Server::new().prepare($ctx.clone());
        let $app = test::init_service(App::new().configure(|c| mounted.configure(c))).await;
    };
}

#[actix_web::test]
async fn logout_revokes_every_token_of_the_user() {
    setup!(db, ctx, app, common::config());
    register(&ctx, "a@example.com", "password123").await;
    let t1 = login(&ctx, "a@example.com", "password123").await.unwrap();
    let t2 = login(&ctx, "a@example.com", "password123").await.unwrap();
    let me = || test::TestRequest::get().uri("/api/v1/auth/me");

    assert_eq!(send(&app, bearer(me(), &t2)).await.0, StatusCode::OK);
    let logout = test::TestRequest::post().uri("/api/v1/auth/logout");
    assert_eq!(
        send(&app, bearer(logout, &t1)).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        send(&app, bearer(me(), &t1)).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        send(&app, bearer(me(), &t2)).await.0,
        StatusCode::UNAUTHORIZED
    );

    // Login ulang memberi token yang berlaku lagi.
    let t3 = login(&ctx, "a@example.com", "password123").await.unwrap();
    assert_eq!(send(&app, bearer(me(), &t3)).await.0, StatusCode::OK);
    db.drop().await;
}

#[actix_web::test]
async fn change_password_requires_current_and_revokes_old_tokens() {
    setup!(db, ctx, app, common::config());
    register(&ctx, "a@example.com", "password123").await;
    let old = login(&ctx, "a@example.com", "password123").await.unwrap();
    let change = |token: &str, current: &str| {
        bearer(test::TestRequest::put().uri("/api/v1/auth/password"), token).set_json(json!({
            "current_password": current,
            "new_password": "password-baru-456",
        }))
    };

    let (status, body) = send(&app, change(&old, "salah-sekali")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["errors"]["current_password"].is_array(), "{body}");

    let (status, body) = send(&app, change(&old, "password123")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let new = body["data"]["access_token"].as_str().unwrap().to_string();

    let me = |t: &str| bearer(test::TestRequest::get().uri("/api/v1/auth/me"), t);
    assert_eq!(send(&app, me(&old)).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(send(&app, me(&new)).await.0, StatusCode::OK);
    assert!(login(&ctx, "a@example.com", "password123").await.is_none());
    assert!(
        login(&ctx, "a@example.com", "password-baru-456")
            .await
            .is_some()
    );
    db.drop().await;
}

#[actix_web::test]
async fn registration_can_be_disabled() {
    let mut config: Config = (*common::config()).clone();
    config.auth_registration = false;
    setup!(db, ctx, app, std::sync::Arc::new(config));
    let req = test::TestRequest::post()
        .uri("/api/v1/auth/register")
        .set_json(json!({"email": "a@example.com", "name": "A", "password": "password123"}));
    assert_eq!(send(&app, req).await.0, StatusCode::NOT_FOUND);

    // Login tetap tersedia.
    let req = test::TestRequest::post()
        .uri("/api/v1/auth/login")
        .set_json(json!({"email": "a@example.com", "password": "password123"}));
    assert_eq!(send(&app, req).await.0, StatusCode::UNAUTHORIZED);
    db.drop().await;
}

async fn is_super_admin(pool: &sqlx::PgPool, email: &str) -> bool {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM user_has_roles ur
           JOIN users u ON u.id = ur.user_id JOIN roles r ON r.id = ur.role_id
          WHERE u.email = $1 AND r.name = 'super-admin')",
    )
    .bind(email)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[actix_web::test]
async fn superadmin_seed_creates_once_and_never_promotes_existing_account() {
    setup!(db, ctx, _app, common::config());
    let seed = |email: &str| SuperAdminSeed {
        email: email.into(),
        name: "Super Admin".into(),
        password: "rahasia-seed-123".into(),
    };

    // Akun baru dibuat dengan role super-admin; panggilan ulang idempoten.
    assert!(
        ctx.auth
            .ensure_superadmin(&seed("root@example.com"))
            .await
            .unwrap()
    );
    assert!(
        !ctx.auth
            .ensure_superadmin(&seed("root@example.com"))
            .await
            .unwrap()
    );
    assert!(is_super_admin(&db.pool, "root@example.com").await);

    // Seseorang mendaftar lebih dulu dengan email seed: tidak boleh dipromosikan,
    // dan password miliknya tidak ditimpa.
    register(&ctx, "late@example.com", "password-penyerang").await;
    assert!(
        !ctx.auth
            .ensure_superadmin(&seed("late@example.com"))
            .await
            .unwrap()
    );
    assert!(!is_super_admin(&db.pool, "late@example.com").await);
    assert!(
        login(&ctx, "late@example.com", "password-penyerang")
            .await
            .is_some()
    );
    db.drop().await;
}

async fn grant_role(pool: &sqlx::PgPool, email: &str, role: &str) {
    sqlx::query(
        "INSERT INTO user_has_roles (user_id, role_id)
         SELECT u.id, r.id FROM users u, roles r WHERE u.email = $1 AND r.name = $2",
    )
    .bind(email)
    .bind(role)
    .execute(pool)
    .await
    .unwrap();
}

async fn user_id(pool: &sqlx::PgPool, email: &str) -> uuid::Uuid {
    sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[actix_web::test]
async fn framework_permissions_cannot_be_deleted_but_app_permissions_can() {
    setup!(db, ctx, app, common::config());
    register(&ctx, "root@example.com", "password123").await;
    grant_role(&db.pool, "root@example.com", "super-admin").await;
    let root = login(&ctx, "root@example.com", "password123")
        .await
        .unwrap();
    let delete = |id: i64| {
        bearer(
            test::TestRequest::delete().uri(&format!("/api/v1/permissions/{id}")),
            &root,
        )
    };

    for name in rustrest::rbac::domain::FRAMEWORK_PERMISSIONS {
        let id: i64 = sqlx::query_scalar("SELECT id FROM permissions WHERE name = $1")
            .bind(name)
            .fetch_one(&db.pool)
            .await
            .unwrap_or_else(|_| panic!("permission {name} tidak di-seed migration"));
        assert_eq!(
            send(&app, delete(id)).await.0,
            StatusCode::FORBIDDEN,
            "{name}"
        );
    }

    let create = bearer(test::TestRequest::post().uri("/api/v1/permissions"), &root)
        .set_json(json!({"name": "reports.view"}));
    let (status, body) = send(&app, create).await;
    assert_eq!(status, StatusCode::CREATED);
    let id = body["data"]["id"].as_i64().unwrap();
    assert_eq!(send(&app, delete(id)).await.0, StatusCode::NO_CONTENT);
    assert_eq!(send(&app, delete(id)).await.0, StatusCode::NOT_FOUND);
    db.drop().await;
}

#[actix_web::test]
async fn admin_creates_resets_and_disables_users() {
    setup!(db, ctx, app, common::config());
    register(&ctx, "admin@example.com", "password123").await;
    grant_role(&db.pool, "admin@example.com", "admin").await;
    let admin = login(&ctx, "admin@example.com", "password123")
        .await
        .unwrap();
    let me = |t: &str| bearer(test::TestRequest::get().uri("/api/v1/auth/me"), t);

    // Buat akun: butuh users.manage.
    let create = |t: &str, email: &str| {
        bearer(test::TestRequest::post().uri("/api/v1/users"), t)
            .set_json(json!({"email": email, "name": "Staf", "password": "awal-12345"}))
    };
    let (status, body) = send(&app, create(&admin, "staf@example.com")).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let staf_id = body["data"]["id"].as_str().unwrap().to_string();
    let staf = login(&ctx, "staf@example.com", "awal-12345").await.unwrap();
    assert_eq!(
        send(&app, create(&staf, "x@example.com")).await.0,
        StatusCode::FORBIDDEN
    );

    // Reset password: token lama dicabut, password baru berlaku.
    let reset = bearer(
        test::TestRequest::put().uri(&format!("/api/v1/users/{staf_id}/password")),
        &admin,
    )
    .set_json(json!({"password": "baru-67890"}));
    assert_eq!(send(&app, reset).await.0, StatusCode::OK);
    assert_eq!(send(&app, me(&staf)).await.0, StatusCode::UNAUTHORIZED);
    let staf = login(&ctx, "staf@example.com", "baru-67890").await.unwrap();

    // Nonaktifkan: token ditolak, login 403; aktifkan kembali: token lama tetap mati.
    let status = |t: &str, id: &str, disabled: bool| {
        bearer(
            test::TestRequest::put().uri(&format!("/api/v1/users/{id}/status")),
            t,
        )
        .set_json(json!({ "disabled": disabled }))
    };
    let (code, body) = send(&app, status(&admin, &staf_id, true)).await;
    assert_eq!(code, StatusCode::OK);
    assert!(body["data"]["disabled_at"].is_string(), "{body}");
    assert_eq!(send(&app, me(&staf)).await.0, StatusCode::UNAUTHORIZED);
    let login_req = test::TestRequest::post()
        .uri("/api/v1/auth/login")
        .set_json(json!({"email": "staf@example.com", "password": "baru-67890"}));
    assert_eq!(send(&app, login_req).await.0, StatusCode::FORBIDDEN);

    let (code, body) = send(&app, status(&admin, &staf_id, false)).await;
    assert_eq!(code, StatusCode::OK);
    assert!(body["data"]["disabled_at"].is_null());
    assert_eq!(send(&app, me(&staf)).await.0, StatusCode::UNAUTHORIZED);
    let staf = login(&ctx, "staf@example.com", "baru-67890").await.unwrap();
    assert_eq!(send(&app, me(&staf)).await.0, StatusCode::OK);

    // Tidak bisa menonaktifkan diri sendiri.
    let admin_id = user_id(&db.pool, "admin@example.com").await.to_string();
    assert_eq!(
        send(&app, status(&admin, &admin_id, true)).await.0,
        StatusCode::FORBIDDEN
    );
    db.drop().await;
}

#[actix_web::test]
async fn only_super_admin_can_manage_super_admin_accounts() {
    setup!(db, ctx, app, common::config());
    for (email, role) in [
        ("admin@example.com", "admin"),
        ("root@example.com", "super-admin"),
    ] {
        register(&ctx, email, "password123").await;
        grant_role(&db.pool, email, role).await;
    }
    let admin = login(&ctx, "admin@example.com", "password123")
        .await
        .unwrap();
    let root = login(&ctx, "root@example.com", "password123")
        .await
        .unwrap();
    let root_id = user_id(&db.pool, "root@example.com").await;
    let admin_id = user_id(&db.pool, "admin@example.com").await;
    let put = |t: &str, uri: String, body: Value| {
        bearer(test::TestRequest::put().uri(&uri), t).set_json(body)
    };

    let reset = |t: &str, id| {
        put(
            t,
            format!("/api/v1/users/{id}/password"),
            json!({"password": "diambil-alih"}),
        )
    };
    let disable = |t: &str, id| {
        put(
            t,
            format!("/api/v1/users/{id}/status"),
            json!({"disabled": true}),
        )
    };
    assert_eq!(
        send(&app, reset(&admin, root_id)).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(&app, disable(&admin, root_id)).await.0,
        StatusCode::FORBIDDEN
    );
    assert!(
        login(&ctx, "root@example.com", "password123")
            .await
            .is_some()
    );

    assert_eq!(send(&app, disable(&root, admin_id)).await.0, StatusCode::OK);
    let missing = uuid::Uuid::new_v4();
    assert_eq!(
        send(&app, reset(&root, missing)).await.0,
        StatusCode::NOT_FOUND
    );
    db.drop().await;
}
