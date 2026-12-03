//! Utilitas test: database terisolasi per test (schema acak di `DATABASE_URL`).

#![allow(dead_code)]

use sqlx::{PgPool, postgres::PgPoolOptions};

pub struct TestDb {
    pub pool: PgPool,
    admin: PgPool,
    schema: String,
}

impl TestDb {
    /// `None` bila `DATABASE_URL` tidak diset (test DB dilewati).
    pub async fn new() -> Option<Self> {
        let _ = dotenvy::from_filename("../../.env.development");
        let Ok(url) = std::env::var("DATABASE_URL") else {
            eprintln!("DATABASE_URL tidak diset; test database dilewati");
            return None;
        };
        let schema = format!("rr_test_{}", uuid::Uuid::new_v4().simple());
        let admin = PgPoolOptions::new()
            .max_connections(1)
            .connect(&url)
            .await
            .unwrap();
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
            .execute(&admin)
            .await
            .unwrap();
        let path = schema.clone();
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .after_connect(move |conn, _| {
                let sql = format!("SET search_path TO {path}, public");
                Box::pin(async move {
                    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
                        .execute(conn)
                        .await?;
                    Ok(())
                })
            })
            .connect(&url)
            .await
            .unwrap();
        Some(Self {
            pool,
            admin,
            schema,
        })
    }

    pub async fn drop(self) {
        self.pool.close().await;
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "DROP SCHEMA {} CASCADE",
            self.schema
        )))
        .execute(&self.admin)
        .await
        .unwrap();
    }
}

/// Config dari `.env.development` (dimuat oleh `TestDb::new`).
pub fn config() -> std::sync::Arc<rustrest::config::Config> {
    std::sync::Arc::new(rustrest::config::Config::from_env().expect("config test"))
}

// ---------------------------------------------------------------------------
// HTTP: memanggil `Router` langsung (tanpa membuka port).

use axum::{
    Router,
    body::{Body, Bytes},
    extract::connect_info::MockConnectInfo,
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use serde_json::Value;
use tower::ServiceExt;

/// Rate limiter membaca IP klien; server sungguhan selalu punya peer address.
pub fn with_peer(router: Router) -> Router {
    router.layer(MockConnectInfo(std::net::SocketAddr::from((
        [203, 0, 113, 7],
        4000,
    ))))
}

/// Router lengkap rustrest (bawaan + middleware) di atas `ctx`.
pub fn app(server: rustrest::Server, ctx: rustrest::Ctx) -> Router {
    with_peer(server.router(ctx))
}

pub struct Resp {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Bytes,
}

impl Resp {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn header(&self, name: header::HeaderName) -> &str {
        self.headers
            .get(&name)
            .unwrap_or_else(|| panic!("header {name} tidak ada"))
            .to_str()
            .unwrap()
    }
}

pub async fn send(app: &Router, req: impl Into<Request<Body>>) -> Resp {
    let res = app.clone().oneshot(req.into()).await.unwrap();
    let (parts, body) = res.into_parts();
    Resp {
        status: parts.status,
        headers: parts.headers,
        body: axum::body::to_bytes(body, usize::MAX).await.unwrap(),
    }
}

/// Builder request ringkas: `Req::get("/x").bearer(t)`, `.json(..)`, `.body(..)`.
pub struct Req(axum::http::request::Builder);

impl Req {
    pub fn new(method: Method, uri: &str) -> Self {
        Self(Request::builder().method(method).uri(uri))
    }
    pub fn get(uri: &str) -> Self {
        Self::new(Method::GET, uri)
    }
    pub fn post(uri: &str) -> Self {
        Self::new(Method::POST, uri)
    }
    pub fn put(uri: &str) -> Self {
        Self::new(Method::PUT, uri)
    }
    pub fn delete(uri: &str) -> Self {
        Self::new(Method::DELETE, uri)
    }
    pub fn header(self, name: impl AsRef<str>, value: impl AsRef<str>) -> Self {
        Self(self.0.header(name.as_ref(), value.as_ref()))
    }
    pub fn bearer(self, token: &str) -> Self {
        self.header("authorization", format!("Bearer {token}"))
    }
    pub fn json(self, value: Value) -> Request<Body> {
        self.header("content-type", "application/json")
            .body(value.to_string())
    }
    pub fn body(self, body: impl Into<Body>) -> Request<Body> {
        self.0.body(body.into()).unwrap()
    }
}

impl From<Req> for Request<Body> {
    fn from(r: Req) -> Self {
        r.body(Body::empty())
    }
}

/// Field form multipart untuk [`multipart`].
pub enum Part {
    Text(&'static str, &'static str),
    File(&'static str, &'static str, Vec<u8>),
}

/// Body `multipart/form-data` + nilai header `Content-Type`-nya.
pub fn multipart(parts: Vec<Part>) -> (Vec<u8>, String) {
    const BOUNDARY: &str = "rustrest-test-boundary";
    let mut body = Vec::new();
    for part in parts {
        body.extend_from_slice(format!("--{BOUNDARY}\r\n").as_bytes());
        match part {
            Part::Text(name, value) => {
                body.extend_from_slice(
                    format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}")
                        .as_bytes(),
                );
            }
            Part::File(name, filename, data) => {
                body.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\n\
                         Content-Type: application/octet-stream\r\n\r\n"
                    )
                    .as_bytes(),
                );
                body.extend_from_slice(&data);
            }
        }
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    (body, format!("multipart/form-data; boundary={BOUNDARY}"))
}
