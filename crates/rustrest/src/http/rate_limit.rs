//! Rate limit per IP klien (token bucket `governor`), sadar reverse proxy.
//!
//! Header `X-Real-IP` hanya dipercaya bila koneksi datang dari IP proxy di
//! `TRUSTED_PROXIES`; selain itu dipakai IP peer langsung (tidak bisa dipalsukan).
//! IP peer dibaca dari `ConnectInfo<SocketAddr>` yang dipasang [`crate::Server`]
//! (di test: `axum::extract::connect_info::MockConnectInfo`).

use std::{
    net::{IpAddr, SocketAddr},
    num::NonZeroU32,
    sync::Arc,
    time::Duration,
};

use axum::{
    extract::{ConnectInfo, Request, State},
    http::{HeaderValue, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use governor::{
    DefaultKeyedRateLimiter, Quota, RateLimiter,
    clock::{Clock, DefaultClock},
};

use crate::error::AppError;

/// Di atas jumlah IP ini, entri yang bucket-nya sudah penuh kembali dibuang
/// agar memori tidak tumbuh tanpa batas.
const PRUNE_ABOVE: usize = 10_000;

/// Murah di-clone; semua clone berbagi bucket yang sama.
#[derive(Clone)]
pub struct Limiter {
    inner: Arc<Inner>,
}

struct Inner {
    limiter: DefaultKeyedRateLimiter<IpAddr>,
    trusted_proxies: Vec<IpAddr>,
}

impl Limiter {
    /// Satu token kembali setiap `period`; maksimal `burst` request beruntun.
    pub fn new(trusted_proxies: &[IpAddr], period: Duration, burst: u32) -> Self {
        let quota = Quota::with_period(period.max(Duration::from_millis(1)))
            .expect("periode > 0")
            .allow_burst(NonZeroU32::new(burst.max(1)).expect("burst > 0"));
        Self {
            inner: Arc::new(Inner {
                limiter: RateLimiter::keyed(quota),
                trusted_proxies: trusted_proxies.to_vec(),
            }),
        }
    }

    /// `n` request per menit.
    pub fn per_minute(trusted_proxies: &[IpAddr], n: u64, burst: u32) -> Self {
        Self::new(
            trusted_proxies,
            Duration::from_millis(60_000 / n.max(1)),
            burst,
        )
    }

    /// `n` request per detik.
    pub fn per_second(trusted_proxies: &[IpAddr], n: u64, burst: u32) -> Self {
        Self::new(
            trusted_proxies,
            Duration::from_millis(1000 / n.max(1)),
            burst,
        )
    }

    fn client_ip(&self, peer: IpAddr, req: &Request) -> IpAddr {
        if !self.inner.trusted_proxies.contains(&peer) {
            return peer;
        }
        req.headers()
            .get("x-real-ip")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(peer)
    }
}

/// Middleware: `from_fn_with_state(limiter, rate_limit::enforce)`.
pub async fn enforce(
    State(limiter): State<Limiter>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    req: Request,
    next: Next,
) -> Response {
    let ip = limiter.client_ip(peer.ip(), &req);
    let inner = &limiter.inner.limiter;
    if inner.len() > PRUNE_ABOVE {
        inner.retain_recent();
    }
    match inner.check_key(&ip) {
        Ok(()) => next.run(req).await,
        Err(not_until) => {
            let wait = not_until.wait_time_from(DefaultClock::default().now());
            let secs = wait.as_secs() + u64::from(wait.subsec_nanos() > 0);
            let mut res = AppError::TooManyRequests(format!(
                "Terlalu banyak request, coba lagi dalam {secs} detik"
            ))
            .into_response();
            res.headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(secs));
            res
        }
    }
}
