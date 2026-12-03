mod common;

use axum::{Extension, Router, http::StatusCode, routing::get};
use common::{Req, send};
use rustrest::{Builtin, Ctx, Server, storage::Storage};

#[derive(Clone)]
struct Greeting(&'static str);

async fn hello(Extension(g): Extension<Greeting>) -> &'static str {
    g.0
}

fn ctx(db: &common::TestDb) -> Ctx {
    Ctx::new(
        db.pool.clone(),
        common::config(),
        Storage::in_memory("/storage", 1024),
    )
}

#[tokio::test]
async fn builder_mounts_builtins_app_routes_and_state() {
    let Some(db) = common::TestDb::new().await else {
        return;
    };
    let server = Server::new()
        .state(|_| Greeting("halo"))
        .routes(Router::new().route("/hello", get(hello)));
    let app = common::app(server, ctx(&db));

    let r = send(&app, Req::get("/api/v1/hello")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.text(), "halo");
    assert!(!r.header(rustrest::http::request_id::HEADER).is_empty());
    assert_eq!(r.header(axum::http::header::X_FRAME_OPTIONS), "DENY");

    assert_eq!(send(&app, Req::get("/health")).await.status, StatusCode::OK);
    assert_eq!(
        send(&app, Req::get("/api/v1/roles")).await.status,
        StatusCode::UNAUTHORIZED
    );
    let r = send(&app, Req::get("/tidak-ada")).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.json()["status"], "error");
    let r = send(&app, Req::delete("/health")).await;
    assert_eq!(r.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(r.json()["status"], "error");

    db.drop().await;
}

#[tokio::test]
async fn extractor_errors_are_uniform_json() {
    let Some(db) = common::TestDb::new().await else {
        return;
    };
    rustrest::db::migrate(&db.pool, &sqlx::migrate::Migrator::DEFAULT)
        .await
        .unwrap();
    let app = common::app(Server::new(), ctx(&db));

    // JSON rusak, tanpa Content-Type, terlalu besar → semuanya JSON `status: error`.
    let r = send(
        &app,
        Req::post("/api/v1/auth/login")
            .header("content-type", "application/json")
            .body("{"),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(r.json()["status"], "error", "{}", r.text());

    let r = send(&app, Req::post("/api/v1/auth/login").body("{}")).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(r.json()["message"], "Content-Type harus application/json");

    let big = format!("{{\"email\":\"{}\"}}", "a".repeat(70 * 1024));
    let r = send(
        &app,
        Req::post("/api/v1/auth/login")
            .header("content-type", "application/json")
            .body(big),
    )
    .await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(r.json()["status"], "error");

    db.drop().await;
}

#[tokio::test]
async fn builtin_groups_can_be_disabled() {
    let Some(db) = common::TestDb::new().await else {
        return;
    };
    let app = common::app(Server::new().without(Builtin::Rbac), ctx(&db));

    assert_eq!(
        send(&app, Req::get("/api/v1/roles")).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(&app, Req::get("/api/v1/users")).await.status,
        StatusCode::UNAUTHORIZED
    );

    db.drop().await;
}

#[tokio::test]
async fn welcome_page_served_at_root_with_strict_csp() {
    let Some(db) = common::TestDb::new().await else {
        return;
    };
    let app = common::app(Server::new(), ctx(&db));

    let r = send(&app, Req::get("/")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(
        r.header(axum::http::header::CONTENT_TYPE)
            .starts_with("text/html")
    );
    let body = r.text();
    assert!(body.contains("<h1>rustrest</h1>"));
    let csp = r.header(axum::http::header::CONTENT_SECURITY_POLICY);
    assert!(csp.contains("script-src 'self'"), "{csp}");
    assert!(!csp.contains("unsafe-inline"), "{csp}");
    assert!(
        !body.contains("<script>") && !body.contains("style=\""),
        "tidak boleh ada inline script/style"
    );

    for (uri, ct) in [
        ("/_rustrest/welcome.css", "text/css"),
        ("/_rustrest/welcome.js", "text/javascript"),
    ] {
        let r = send(&app, Req::get(uri)).await;
        assert_eq!(r.status, StatusCode::OK, "{uri}");
        assert!(
            r.header(axum::http::header::CONTENT_TYPE).starts_with(ct),
            "{uri}"
        );
        assert_eq!(
            r.header(axum::http::header::CACHE_CONTROL),
            "public, max-age=3600"
        );
        assert!(!r.body.is_empty());
    }
    db.drop().await;
}

#[tokio::test]
async fn welcome_page_can_be_disabled() {
    let Some(db) = common::TestDb::new().await else {
        return;
    };
    let app = common::app(Server::new().without(Builtin::Welcome), ctx(&db));
    assert_eq!(
        send(&app, Req::get("/")).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(&app, Req::get("/_rustrest/welcome.js")).await.status,
        StatusCode::NOT_FOUND
    );
    db.drop().await;
}
