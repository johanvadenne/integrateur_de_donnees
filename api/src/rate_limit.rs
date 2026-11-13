//! Rate limit mémoire pour `/api/auth/*` (FT-09).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use actix_web::dev::{Service, ServiceRequest, ServiceResponse, Transform};
use actix_web::Error;
use futures_util::future::{ok, LocalBoxFuture, Ready};

use crate::error::AppError;

#[derive(Default)]
pub struct AuthRateLimit;

pub struct AuthRateLimitMiddleware<S> {
    service: S,
    state: &'static RateLimitState,
}

struct RateLimitState {
    buckets: Mutex<HashMap<String, Vec<Instant>>>,
    max: usize,
    window: Duration,
}

fn state() -> &'static RateLimitState {
    use std::sync::OnceLock;
    static STATE: OnceLock<RateLimitState> = OnceLock::new();
    STATE.get_or_init(|| {
        let max = std::env::var("RATE_LIMIT_AUTH_PER_MIN")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(30);
        RateLimitState {
            buckets: Mutex::new(HashMap::new()),
            max,
            window: Duration::from_secs(60),
        }
    })
}

fn client_key(req: &ServiceRequest) -> String {
    let info = req.connection_info();
    info.realip_remote_addr()
        .or_else(|| info.peer_addr())
        .unwrap_or("unknown")
        .to_string()
}

impl RateLimitState {
    fn check(&self, key: &str) -> bool {
        let Ok(mut map) = self.buckets.lock() else {
            return true;
        };
        let now = Instant::now();
        let entry = map.entry(key.to_string()).or_default();
        entry.retain(|t| now.duration_since(*t) < self.window);
        if entry.len() >= self.max {
            return false;
        }
        entry.push(now);
        true
    }
}

impl<S, B> Transform<S, ServiceRequest> for AuthRateLimit
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    S::Future: 'static,
    B: 'static,
{
    type Response = ServiceResponse<B>;
    type Error = Error;
    type Transform = AuthRateLimitMiddleware<S>;
    type InitError = ();
    type Future = Ready<Result<Self::Transform, Self::InitError>>;

    fn new_transform(&self, service: S) -> Self::Future {
        ok(AuthRateLimitMiddleware {
            service,
            state: state(),
        })
    }
}

impl<S, B> Service<ServiceRequest> for AuthRateLimitMiddleware<S>
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    S::Future: 'static,
    B: 'static,
{
    type Response = ServiceResponse<B>;
    type Error = Error;
    type Future = LocalBoxFuture<'static, Result<Self::Response, Self::Error>>;

    actix_web::dev::forward_ready!(service);

    fn call(&self, req: ServiceRequest) -> Self::Future {
        let key = client_key(&req);
        if !self.state.check(&key) {
            let err: Error = AppError::TooManyRequests(
                "trop de tentatives — réessayez dans une minute".into(),
            )
            .into();
            return Box::pin(async move { Err(err) });
        }
        let fut = self.service.call(req);
        Box::pin(async move { fut.await })
    }
}

