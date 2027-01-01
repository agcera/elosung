pub mod activity;
pub mod app_builds;
pub mod archive;
pub mod attachments;
pub mod audit;
pub mod auth;
pub mod catalog;
pub mod config;
pub mod customers;
pub mod db;
pub mod debts;
pub mod email;
pub mod error;
pub mod expenses;
pub mod idempotency;
pub mod pagination;
pub mod payments;
pub mod pdf;
pub mod procurement;
pub mod proformas;
pub mod reports;
pub mod routes;
pub mod sales;
pub mod search;
pub mod seed;
pub mod site;
pub mod stock;
pub mod storage;
pub mod users;

use std::{sync::Arc, time::Duration};

use sqlx::PgPool;

use crate::{auth::rate_limit::RateLimiter, config::Config, email::Mailer};

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../migrations");

pub struct Limits {
    /// Failed sign-ins per account and IP address, activation, password reset: 10 per key per 15 minutes.
    pub auth: RateLimiter,
    /// Failed sign-ins per IP address: 100 per 15 minutes, so staff behind one office connection share a wide limit.
    pub login_ip: RateLimiter,
    /// Failed sign-ins per account from addresses it has never signed in from: 30 per 15 minutes.
    pub login_account: RateLimiter,
    /// Public quote requests per IP address: 5 per hour.
    pub quote_requests: RateLimiter,
    /// Screen reports from the app: 120 per user per minute, for several open tabs.
    pub activity: RateLimiter,
    /// Error reports from the app: 20 per user per minute.
    pub app_errors: RateLimiter,
    /// Token refresh: 60 per key per minute.
    pub refresh: RateLimiter,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            auth: RateLimiter::new(10, Duration::from_secs(15 * 60)),
            login_ip: RateLimiter::new(100, Duration::from_secs(15 * 60)),
            login_account: RateLimiter::new(30, Duration::from_secs(15 * 60)),
            quote_requests: RateLimiter::new(5, Duration::from_secs(60 * 60)),
            activity: RateLimiter::new(120, Duration::from_secs(60)),
            app_errors: RateLimiter::new(20, Duration::from_secs(60)),
            refresh: RateLimiter::new(60, Duration::from_secs(60)),
        }
    }
}

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub config: Arc<Config>,
    pub mailer: Mailer,
    pub limits: Arc<Limits>,
    pub storage: storage::Store,
}
