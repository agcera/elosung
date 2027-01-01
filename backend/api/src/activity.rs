//! Who is using the app now and what users did: the app reports its screen and errors, and a
//! middleware records what the API did for them. Reading it is for admins only.

use std::{
    sync::{Arc, OnceLock},
    time::Instant,
};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, MatchedPath, Query, Request, State},
    http::{Method, StatusCode},
    middleware::Next,
    response::Response,
    routing::{get, post},
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    AppState,
    auth::{AuthUser, Role, client_ip},
    error::{ApiError, ApiResult},
    pagination::{Page, PageParams, like},
};

/// A silence longer than this starts a new visit.
const VISIT_GAP_SECS: f64 = 300.0;
/// The app reports every 30 seconds; a user counts as online until three reports are missing.
const ONLINE_SECS: f64 = 90.0;
const KEEP_LOG_DAYS: i32 = 90;
const KEEP_VISIT_MONTHS: i32 = 13;
const MAX_SCREEN: usize = 200;
const MAX_ERROR: usize = 500;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/activity/ping", post(ping))
        .route("/activity/errors", post(app_error))
        .layer(DefaultBodyLimit::max(4 * 1024))
        .route("/activity/now", get(now))
        .route("/activity/usage", get(usage))
        .route("/activity/log", get(log))
}

// Reports from the app --------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Platform {
    Web,
    Ios,
    Android,
}

impl Platform {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::Ios => "ios",
            Self::Android => "android",
        }
    }
}

#[derive(Deserialize)]
struct PingInput {
    /// Chosen by the app each time it starts, so two tabs of one user are two visits.
    app_id: Uuid,
    platform: Platform,
    screen: String,
}

/// A path without a query: queries can carry search terms and one-time tokens.
fn check_screen(screen: &str) -> ApiResult<()> {
    if screen.starts_with('/')
        && screen.len() <= MAX_SCREEN
        && !screen.contains(['?', '#'])
        && !screen.chars().any(char::is_control)
    {
        Ok(())
    } else {
        Err(ApiError::validation(
            "invalid_screen",
            "screen",
            "a path of at most 200 characters",
        ))
    }
}

async fn ping(
    State(state): State<AppState>,
    user: AuthUser,
    Json(input): Json<PingInput>,
) -> ApiResult<StatusCode> {
    check_screen(&input.screen)?;
    if !state.limits.activity.check(&user.id.to_string()) {
        return Err(ApiError::RateLimited);
    }
    let mut tx = state.db.begin().await?;
    // Two reports of one app at the same moment must not start two visits.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind(input.app_id)
        .execute(&mut *tx)
        .await?;
    let current: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT id, screen FROM app_visits
          WHERE app_id = $1 AND user_id = $2 AND last_seen_at > clock_timestamp() - make_interval(secs => $3)
          ORDER BY last_seen_at DESC LIMIT 1",
    )
    .bind(input.app_id)
    .bind(user.id)
    .bind(VISIT_GAP_SECS)
    .fetch_optional(&mut *tx)
    .await?;
    let opened = current.as_ref().is_none_or(|(_, s)| *s != input.screen);
    if let Some((visit, _)) = current {
        sqlx::query(
            "UPDATE app_visits SET last_seen_at = clock_timestamp(), screen = $2, ip_address = $3::inet
              WHERE id = $1",
        )
        .bind(visit)
        .bind(&input.screen)
        .bind(&user.ctx.ip)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query(
            "INSERT INTO app_visits (app_id, user_id, platform, screen, ip_address, user_agent, started_at, last_seen_at)
             SELECT $1, $2, $3, $4, $5::inet, $6, t, t FROM clock_timestamp() t",
        )
        .bind(input.app_id)
        .bind(user.id)
        .bind(input.platform.as_str())
        .bind(&input.screen)
        .bind(&user.ctx.ip)
        .bind(&user.ctx.user_agent)
        .execute(&mut *tx)
        .await?;
    }
    if opened {
        sqlx::query(
            "INSERT INTO activity_log (user_id, kind, screen, ip_address) VALUES ($1, 'SCREEN', $2, $3::inet)",
        )
        .bind(user.id)
        .bind(&input.screen)
        .bind(&user.ctx.ip)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct AppErrorInput {
    platform: Platform,
    screen: String,
    message: String,
}

async fn app_error(
    State(state): State<AppState>,
    user: AuthUser,
    Json(input): Json<AppErrorInput>,
) -> ApiResult<StatusCode> {
    check_screen(&input.screen)?;
    if !state.limits.app_errors.check(&user.id.to_string()) {
        return Err(ApiError::RateLimited);
    }
    let message: String = input
        .message
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_ERROR)
        .collect();
    tracing::warn!(user_id = %user.id, platform = input.platform.as_str(), screen = input.screen, message, "app error");
    sqlx::query(
        "INSERT INTO activity_log (user_id, kind, screen, detail, ip_address)
         VALUES ($1, 'APP_ERROR', $2, $3, $4::inet)",
    )
    .bind(user.id)
    .bind(&input.screen)
    .bind(&message)
    .bind(&user.ctx.ip)
    .execute(&state.db)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

// What the API did ------------------------------------------------------------

/// Filled in by the `AuthUser` extractor, so the middleware knows who made the request.
#[derive(Clone, Default)]
pub struct SignedInUser(pub Arc<OnceLock<Uuid>>);

/// Writes one log line per request, and an activity entry for each change or refusal a signed-in
/// user gets. Routes are logged as templates, because addresses can carry one-time tokens.
pub async fn record(State(state): State<AppState>, mut req: Request, next: Next) -> Response {
    let user = SignedInUser::default();
    req.extensions_mut().insert(user.clone());
    let method = req.method().clone();
    let route = req.extensions().get::<MatchedPath>().map_or_else(
        || "unknown route".to_string(),
        |p| p.as_str().trim_start_matches("/api/v1").to_string(),
    );
    let ip = client_ip(req.headers(), req.extensions(), state.config.trust_proxy);
    let started = Instant::now();
    let res = next.run(req).await;
    let status = res.status();
    let failed = status.is_client_error() || status.is_server_error();
    if !failed && ["/health", "/activity/ping"].contains(&route.as_str()) {
        return res;
    }
    let duration_ms = started.elapsed().as_millis().min(i32::MAX as u128) as i32;
    let user_id = user.0.get().copied();
    tracing::info!(
        %method, route, status = status.as_u16(), duration_ms, ip,
        user_id = user_id.map(tracing::field::display), "request"
    );
    if let Some(user_id) = user_id
        && !route.starts_with("/activity/")
        && (failed || method != Method::GET)
    {
        // Not awaited: the answer must not wait for its own log entry.
        tokio::spawn(async move {
            let saved = sqlx::query(
                "INSERT INTO activity_log (user_id, kind, detail, method, status, duration_ms, ip_address)
                 VALUES ($1, 'REQUEST', $2, $3, $4, $5, $6::inet)",
            )
            .bind(user_id)
            .bind(route)
            .bind(method.as_str())
            .bind(status.as_u16() as i16)
            .bind(duration_ms)
            .bind(ip)
            .execute(&state.db)
            .await;
            if let Err(e) = saved {
                tracing::error!(error = %e, "activity entry not saved");
            }
        });
    }
    res
}

// Reading ---------------------------------------------------------------------

#[derive(Serialize, sqlx::FromRow)]
struct OnlineVisit {
    id: Uuid,
    user_id: Uuid,
    full_name: String,
    role: Role,
    platform: String,
    screen: String,
    ip_address: Option<String>,
    user_agent: Option<String>,
    started_at: DateTime<Utc>,
    last_seen_at: DateTime<Utc>,
}

#[derive(Serialize)]
struct Now {
    online: Vec<OnlineVisit>,
    users_today: i64,
    users_7_days: i64,
    users_30_days: i64,
}

async fn now(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Now>> {
    user.require(&[Role::Admin])?;
    let online = sqlx::query_as(
        "SELECT v.id, v.user_id, u.full_name, u.role, v.platform, v.screen, host(v.ip_address) AS ip_address,
                v.user_agent, v.started_at, v.last_seen_at
           FROM app_visits v JOIN users u ON u.id = v.user_id
          WHERE v.last_seen_at > now() - make_interval(secs => $1)
          ORDER BY u.full_name, v.started_at",
    )
    .bind(ONLINE_SECS)
    .fetch_all(&state.db)
    .await?;
    let (users_today, users_7_days, users_30_days) = sqlx::query_as(
        "SELECT count(DISTINCT user_id) FILTER (
                    WHERE last_seen_at >= date_trunc('day', now() AT TIME ZONE 'Africa/Kigali') AT TIME ZONE 'Africa/Kigali'),
                count(DISTINCT user_id) FILTER (WHERE last_seen_at >= now() - interval '7 days'),
                count(DISTINCT user_id)
           FROM app_visits WHERE last_seen_at >= now() - interval '30 days'",
    )
    .fetch_one(&state.db)
    .await?;
    Ok(Json(Now {
        online,
        users_today,
        users_7_days,
        users_30_days,
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Bucket {
    Seconds,
    Minutes,
    Hours,
    Days,
    Weeks,
    Months,
}

#[derive(Deserialize)]
struct UsageQuery {
    by: Bucket,
}

#[derive(Serialize, sqlx::FromRow)]
struct UsageBucket {
    starts_at: DateTime<Utc>,
    users: i64,
}

/// How many different users had the app open in each of the latest periods, oldest first.
async fn usage(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<UsageQuery>,
) -> ApiResult<Json<Vec<UsageBucket>>> {
    user.require(&[Role::Admin])?;
    // The start of the current period, its length, how many periods, and how long a report covers.
    let trunc = |unit: &str| format!("date_trunc('{unit}', now() AT TIME ZONE 'Africa/Kigali')");
    let (current, step, count, covers) = match q.by {
        Bucket::Seconds => (
            "date_bin('30 seconds', now() AT TIME ZONE 'Africa/Kigali', timestamp '2000-01-01')"
                .to_string(),
            "30 seconds",
            20,
            "30 seconds",
        ),
        Bucket::Minutes => (trunc("minute"), "1 minute", 60, "30 seconds"),
        Bucket::Hours => (trunc("hour"), "1 hour", 24, "0"),
        Bucket::Days => (trunc("day"), "1 day", 30, "0"),
        Bucket::Weeks => (trunc("week"), "1 week", 12, "0"),
        Bucket::Months => (trunc("month"), "1 month", 12, "0"),
    };
    let buckets = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT b.starts_at, count(DISTINCT v.user_id) AS users
           FROM (SELECT ({current} - n * interval '{step}') AT TIME ZONE 'Africa/Kigali' AS starts_at,
                        ({current} - (n - 1) * interval '{step}') AT TIME ZONE 'Africa/Kigali' AS ends_at
                   FROM generate_series(0, {count} - 1) n) b
           LEFT JOIN app_visits v
             ON v.started_at < b.ends_at AND v.last_seen_at >= b.starts_at - interval '{covers}'
          GROUP BY b.starts_at ORDER BY b.starts_at"
    )))
    .fetch_all(&state.db)
    .await?;
    Ok(Json(buckets))
}

#[derive(Deserialize)]
struct LogQuery {
    /// Part of a user's name.
    q: Option<String>,
    kind: Option<String>,
    /// Kigali calendar dates, inclusive.
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    page: Option<i64>,
    per_page: Option<i64>,
}

#[derive(Serialize, sqlx::FromRow)]
struct LogEntry {
    id: i64,
    occurred_at: DateTime<Utc>,
    user_id: Uuid,
    full_name: String,
    kind: String,
    screen: Option<String>,
    detail: Option<String>,
    method: Option<String>,
    status: Option<i16>,
    duration_ms: Option<i32>,
    ip_address: Option<String>,
}

async fn log(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<LogQuery>,
) -> ApiResult<Json<Page<LogEntry>>> {
    user.require(&[Role::Admin])?;
    if let Some(k) = &f.kind
        && !["SCREEN", "APP_ERROR", "REQUEST"].contains(&k.as_str())
    {
        return Err(ApiError::validation(
            "invalid_kind",
            "kind",
            "SCREEN, APP_ERROR or REQUEST",
        ));
    }
    let pg = PageParams {
        page: f.page,
        per_page: f.per_page,
    };
    let name = like(&f.q);
    let from = "FROM activity_log a JOIN users u ON u.id = a.user_id
               WHERE ($1::text IS NULL OR lower(u.full_name) LIKE $1)
                 AND ($2::text IS NULL OR a.kind = $2)
                 AND ($3::date IS NULL OR a.occurred_at >= ($3::date::timestamp AT TIME ZONE 'Africa/Kigali'))
                 AND ($4::date IS NULL OR a.occurred_at < (($4::date + 1)::timestamp AT TIME ZONE 'Africa/Kigali'))";
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {from}")))
        .bind(&name)
        .bind(&f.kind)
        .bind(f.from)
        .bind(f.to)
        .fetch_one(&state.db)
        .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT a.id, a.occurred_at, a.user_id, u.full_name, a.kind, a.screen, a.detail, a.method, a.status,
                a.duration_ms, host(a.ip_address) AS ip_address
           {from}
          ORDER BY a.id DESC LIMIT $5 OFFSET $6"
    )))
    .bind(&name)
    .bind(&f.kind)
    .bind(f.from)
    .bind(f.to)
    .bind(pg.per_page())
    .bind(pg.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(pg.wrap(items, total)))
}

// Clean-up --------------------------------------------------------------------

/// Deletes entries past their keeping time. Returns how many rows went.
pub async fn purge(db: &sqlx::PgPool) -> sqlx::Result<u64> {
    let entries = sqlx::query(
        "DELETE FROM activity_log WHERE occurred_at < now() - make_interval(days => $1)",
    )
    .bind(KEEP_LOG_DAYS)
    .execute(db)
    .await?;
    let visits = sqlx::query(
        "DELETE FROM app_visits WHERE last_seen_at < now() - make_interval(months => $1)",
    )
    .bind(KEEP_VISIT_MONTHS)
    .execute(db)
    .await?;
    Ok(entries.rows_affected() + visits.rows_affected())
}

/// Cleans up at start and then every hour.
pub async fn purge_loop(state: AppState) {
    let mut every = tokio::time::interval(std::time::Duration::from_secs(3600));
    loop {
        every.tick().await;
        match purge(&state.db).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(rows = n, "old activity deleted"),
            Err(e) => tracing::error!(error = %e, "deleting old activity failed"),
        }
    }
}
