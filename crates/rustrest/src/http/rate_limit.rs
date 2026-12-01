//! Key extractor rate limiting yang sadar reverse proxy.
//!
//! Header `X-Real-IP` hanya dipercaya bila koneksi datang dari IP proxy di
//! `TRUSTED_PROXIES`; selain itu dipakai IP peer langsung (tidak bisa dipalsukan).

use std::net::IpAddr;

use actix_governor::{
    GovernorConfig, GovernorConfigBuilder, KeyExtractor, SimpleKeyExtractionError,
    governor::middleware::NoOpMiddleware,
};
use actix_web::dev::ServiceRequest;

#[derive(Clone)]
pub struct ClientIpKeyExtractor {
    trusted_proxies: Vec<IpAddr>,
}

impl ClientIpKeyExtractor {
    pub fn new(trusted_proxies: Vec<IpAddr>) -> Self {
        Self { trusted_proxies }
    }
}

impl KeyExtractor for ClientIpKeyExtractor {
    type Key = IpAddr;
    type KeyExtractionError = SimpleKeyExtractionError<&'static str>;

    fn extract(&self, req: &ServiceRequest) -> Result<Self::Key, Self::KeyExtractionError> {
        let peer = req
            .peer_addr()
            .map(|s| s.ip())
            .ok_or_else(|| SimpleKeyExtractionError::new("tidak dapat membaca IP klien"))?;
        if !self.trusted_proxies.contains(&peer) {
            return Ok(peer);
        }
        Ok(req
            .headers()
            .get("x-real-ip")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(peer))
    }
}

pub type Limiter = GovernorConfig<ClientIpKeyExtractor, NoOpMiddleware>;

/// Wajib dibuat SEKALI di luar `HttpServer::new`; bila dibuat per worker,
/// tiap worker punya bucket sendiri dan limit jadi berlipat.
pub fn limiter(trusted_proxies: &[IpAddr], ms_per_request: u64, burst: u32) -> Limiter {
    GovernorConfigBuilder::default()
        .key_extractor(ClientIpKeyExtractor::new(trusted_proxies.to_vec()))
        .milliseconds_per_request(ms_per_request.max(1))
        .burst_size(burst.max(1))
        .finish()
        .expect("konfigurasi rate limit tidak valid")
}
