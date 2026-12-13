use std::{net::SocketAddr, sync::Arc};

use anyhow::{Result, bail};
use elosung_api::{AppState, Limits, MIGRATOR, config::Config, email::Mailer, routes, users};
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::{EnvFilter, prelude::*};

const USAGE: &str = "usage:
  elosung-api                                         run the API server
  elosung-api bootstrap-admin <email> <full name>     create the first admin and print an activation link";

/// Error reporting is off unless SENTRY_DSN is set. Request bodies and personal data are not sent.
fn init_sentry() -> Option<sentry::ClientInitGuard> {
    let dsn = std::env::var("SENTRY_DSN")
        .ok()
        .filter(|v| !v.trim().is_empty())?;
    let environment = std::env::var("SENTRY_ENVIRONMENT").unwrap_or_else(|_| "production".into());
    let mut options = sentry::ClientOptions::new()
        .dsn(&dsn)
        .environment(environment)
        .send_default_pii(false);
    if let Some(release) = sentry::release_name!() {
        options = options.release(release);
    }
    Some(sentry::init(options))
}

// Sentry must start before the async runtime, so the runtime is built by hand.
fn main() -> Result<()> {
    let _sentry = init_sentry();
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(run())
}

async fn run() -> Result<()> {
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .with(tracing_subscriber::fmt::layer().json())
        .with(
            sentry::integrations::tracing::ErrorLayer::new()
                .with_filter(tracing_subscriber::filter::LevelFilter::ERROR),
        )
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let config = Config::from_env()?;

    if let (true, Some(url)) = (config.run_migrations, &config.migration_database_url) {
        let owner = PgPoolOptions::new().max_connections(1).connect(url).await?;
        MIGRATOR.run(&owner).await?;
        owner.close().await;
    }

    let db = PgPoolOptions::new()
        .max_connections(10)
        .connect(&config.database_url)
        .await?;
    let mailer = Mailer::from_config(&config.email, &config.email_from, &config.email_from_name)?;
    let storage = elosung_api::storage::connect(&config.storage)?;
    let state = AppState {
        db,
        storage,
        config: Arc::new(config),
        mailer,
        limits: Arc::new(Limits::default()),
    };

    match args.first().map(String::as_str) {
        None => {
            let listener = tokio::net::TcpListener::bind(&state.config.bind_addr).await?;
            tracing::info!(addr = %state.config.bind_addr, "api listening");
            axum::serve(
                listener,
                routes::router(state).into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await?;
        }
        Some("bootstrap-admin") => {
            let (Some(email), name) = (args.get(1), args[2..].join(" ")) else {
                bail!("{USAGE}");
            };
            if name.trim().is_empty() {
                bail!("{USAGE}");
            }
            let link = users::bootstrap_admin(&state, email, &name).await?;
            println!(
                "Administrator created. Open this link within 48 hours to set the password:\n{link}"
            );
        }
        Some(_) => bail!("{USAGE}"),
    }
    Ok(())
}
