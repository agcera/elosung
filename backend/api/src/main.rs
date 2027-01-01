use std::{net::SocketAddr, sync::Arc};

use anyhow::{Result, bail};
use elosung_api::{AppState, Limits, MIGRATOR, config::Config, email::Mailer, routes, seed};
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::{EnvFilter, prelude::*};

const USAGE: &str = "usage:
  elosung-api              run the API server
  elosung-api migrate      apply database migrations and exit
  elosung-api reset        drop all data and schema objects, then migrate (development only)
  elosung-api seed prod    company settings, main store and the first admin (SEED_ADMIN_EMAIL, SEED_ADMIN_NAME)
  elosung-api seed dev     prod seed plus sample data for development (empty database only)";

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
    let migrate_only = matches!(args.first().map(String::as_str), Some("migrate" | "reset"));
    if migrate_only && config.migration_database_url.is_none() {
        bail!("{} needs MIGRATION_DATABASE_URL", args[0]);
    }
    if let (true, Some(url)) = (
        config.run_migrations || migrate_only,
        &config.migration_database_url,
    ) {
        let owner = PgPoolOptions::new().max_connections(1).connect(url).await?;
        if args.first().map(String::as_str) == Some("reset") {
            seed::reset(&owner, config.cookie_secure).await?;
        }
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
            tokio::spawn(elosung_api::debts::reminder_loop(state.clone()));
            tokio::spawn(elosung_api::activity::purge_loop(state.clone()));
            axum::serve(
                listener,
                routes::router(state).into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await?;
        }
        Some("migrate") => println!("Migrations applied."),
        Some("reset") => println!("Database emptied and migrations applied."),
        Some("seed") => {
            let company = seed::load_company(std::path::Path::new(
                &std::env::var("SEED_COMPANY_FILE").unwrap_or_else(|_| "seeds/company.json".into()),
            ))?;
            let env = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
            match args.get(1).map(String::as_str) {
                Some("prod") => {
                    let admin = seed::Admin {
                        email: env("SEED_ADMIN_EMAIL").unwrap_or_default(),
                        full_name: env("SEED_ADMIN_NAME").unwrap_or_else(|| "Administrator".into()),
                    };
                    match seed::prod(&state, &company, &admin).await? {
                        Some(link) => println!(
                            "Company data seeded. Administrator {} created; open this link within 48 hours to set the password:\n{link}",
                            admin.email
                        ),
                        None => println!("Company data seeded. An administrator already exists."),
                    }
                }
                Some("dev") => {
                    let admin = seed::Admin {
                        email: env("SEED_ADMIN_EMAIL")
                            .unwrap_or_else(|| "admin@example.test".into()),
                        full_name: env("SEED_ADMIN_NAME").unwrap_or_else(|| "Dev Admin".into()),
                    };
                    let password = env("SEED_DEV_PASSWORD").unwrap_or_else(|| {
                        format!("dev-{}", hex::encode(rand::random::<[u8; 8]>()))
                    });
                    let summary = seed::dev(&state, &company, &admin, &password).await?;
                    println!(
                        "Development data seeded. Sign in with any of these, password {}:",
                        summary.password
                    );
                    for (who, email) in summary.accounts {
                        println!("  {email:<32} {who}");
                    }
                }
                _ => bail!("{USAGE}"),
            }
        }
        Some(_) => bail!("{USAGE}"),
    }
    Ok(())
}
