mod common;

use actix_web::{
    App, HttpResponse,
    dev::{Service, ServiceResponse},
    http::StatusCode,
    test, web,
};
use rustrest::{Builtin, Ctx, Server, storage::Storage};

/// Rate limiter membaca IP klien; server sungguhan selalu punya peer address.
const PEER: &str = "203.0.113.7:4000";

struct Greeting(&'static str);

async fn hello(g: web::Data<Greeting>) -> HttpResponse {
    HttpResponse::Ok().body(g.0)
}

fn app_routes(cfg: &mut web::ServiceConfig) {
    cfg.route("/hello", web::get().to(hello));
}

/// Status akhir seperti yang diterima client (error middleware → respons).
async fn status<S, B>(app: &S, uri: &str) -> StatusCode
where
    S: Service<actix_http::Request, Response = ServiceResponse<B>, Error = actix_web::Error>,
{
    match test::try_call_service(
        app,
        test::TestRequest::get()
            .uri(uri)
            .peer_addr(PEER.parse().unwrap())
            .to_request(),
    )
    .await
    {
        Ok(res) => res.status(),
        Err(e) => e.as_response_error().status_code(),
    }
}

#[actix_web::test]
async fn builder_mounts_builtins_app_routes_and_state() {
    let Some(db) = common::TestDb::new().await else {
        return;
    };
    let ctx = Ctx::new(
        db.pool.clone(),
        common::config(),
        Storage::in_memory("/storage", 1024),
    );
    let mounted = Server::new()
        .state(|_| Greeting("halo"))
        .routes(app_routes)
        .prepare(web::Data::new(ctx));
    let app = test::init_service(App::new().configure(|c| mounted.configure(c))).await;

    let body = test::call_and_read_body(
        &app,
        test::TestRequest::get()
            .uri("/api/v1/hello")
            .peer_addr(PEER.parse().unwrap())
            .to_request(),
    )
    .await;
    assert_eq!(body, "halo");
    assert_eq!(status(&app, "/health").await, StatusCode::OK);
    assert_eq!(
        status(&app, "/api/v1/roles").await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(status(&app, "/tidak-ada").await, StatusCode::NOT_FOUND);

    db.drop().await;
}

#[actix_web::test]
async fn builtin_groups_can_be_disabled() {
    let Some(db) = common::TestDb::new().await else {
        return;
    };
    let ctx = Ctx::new(
        db.pool.clone(),
        common::config(),
        Storage::in_memory("/storage", 1024),
    );
    let mounted = Server::new()
        .without(Builtin::Rbac)
        .prepare(web::Data::new(ctx));
    let app = test::init_service(App::new().configure(|c| mounted.configure(c))).await;

    assert_eq!(status(&app, "/api/v1/roles").await, StatusCode::NOT_FOUND);
    assert_eq!(
        status(&app, "/api/v1/users").await,
        StatusCode::UNAUTHORIZED
    );

    db.drop().await;
}
