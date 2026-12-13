use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::{get, post, put},
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use super::{AuthUser, Ctx, Role, password, session, tokens};
use crate::{
    AppState, db,
    email::templates,
    error::{ApiError, ApiResult},
};

pub const REFRESH_COOKIE: &str = "elosung_refresh";
pub const CSRF_COOKIE: &str = "elosung_csrf";
pub const CSRF_HEADER: &str = "x-csrf-token";
const COOKIE_PATH: &str = "/api/v1/auth";

pub const ACTIVATION_TTL_HOURS: i64 = 48;
pub const RESET_TTL_HOURS: i64 = 1;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/login", post(login))
        .route("/refresh", post(refresh))
        .route("/logout", post(logout))
        .route("/me", get(me))
        .route("/me/preferences", put(update_preferences))
        .route("/activate", post(activate))
        .route("/link-account", post(link_account))
        .route("/password-reset/request", post(request_reset))
        .route("/password-reset/confirm", post(confirm_reset))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct MeDto {
    pub id: Uuid,
    pub role: Role,
    pub full_name: String,
    pub email: Option<String>,
    pub username: Option<String>,
    pub store_id: Option<Uuid>,
    pub preferred_language: String,
}

async fn load_me(conn: &mut PgConnection, id: Uuid) -> ApiResult<MeDto> {
    sqlx::query_as(
        "SELECT id, role, full_name, email, username, store_id, preferred_language::text AS preferred_language
           FROM users WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or(ApiError::NotFound)
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ClientKind {
    Web,
    Mobile,
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub identifier: String,
    pub password: String,
    pub client: ClientKind,
}

#[derive(Serialize)]
pub struct TokenResponse {
    pub access_token: String,
    pub access_expires_at: DateTime<Utc>,
    /// Returned only to mobile clients; web clients receive it as an HttpOnly cookie.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    pub user: MeDto,
}

fn limited(state: &AppState, key: String) -> ApiResult<()> {
    let limiter = if key.starts_with("refresh:") {
        &state.limits.refresh
    } else {
        &state.limits.auth
    };
    if limiter.check(&key) {
        Ok(())
    } else {
        Err(ApiError::RateLimited)
    }
}

fn with_session_cookies(
    state: &AppState,
    jar: CookieJar,
    refresh: &str,
    expires: DateTime<Utc>,
) -> CookieJar {
    let max_age = time::Duration::seconds((expires - Utc::now()).num_seconds().max(0));
    let refresh_cookie = Cookie::build((REFRESH_COOKIE, refresh.to_string()))
        .http_only(true)
        .secure(state.config.cookie_secure)
        .same_site(SameSite::Strict)
        .path(COOKIE_PATH)
        .max_age(max_age);
    // Double-submit CSRF value: readable by the web app, echoed back in X-CSRF-Token.
    let csrf_cookie = Cookie::build((CSRF_COOKIE, tokens::generate()))
        .http_only(false)
        .secure(state.config.cookie_secure)
        .same_site(SameSite::Strict)
        .path("/")
        .max_age(max_age);
    jar.add(refresh_cookie).add(csrf_cookie)
}

fn clear_session_cookies(jar: CookieJar) -> CookieJar {
    jar.remove(Cookie::build(REFRESH_COOKIE).path(COOKIE_PATH))
        .remove(Cookie::build(CSRF_COOKIE).path("/"))
}

fn check_csrf(jar: &CookieJar, headers: &HeaderMap) -> ApiResult<()> {
    let cookie = jar.get(CSRF_COOKIE).map(|c| c.value().to_string());
    let header = headers.get(CSRF_HEADER).and_then(|v| v.to_str().ok());
    match (cookie, header) {
        (Some(c), Some(h)) if tokens::equal(&c, h) => Ok(()),
        _ => Err(ApiError::Csrf),
    }
}

async fn login(
    State(state): State<AppState>,
    Ctx(ctx): Ctx,
    jar: CookieJar,
    Json(req): Json<LoginRequest>,
) -> ApiResult<(CookieJar, Json<TokenResponse>)> {
    let identifier = req.identifier.trim().to_lowercase();
    // Only failed attempts count: per address, per account and address, and per account from
    // addresses it has never signed in from.
    let ip = super::rate_limit::ip_bucket(ctx.ip.as_deref().unwrap_or_default());
    let ip_key = format!("login:ip:{ip}");
    let id_key = format!("login:id:{identifier}:{ip}");
    let account_key = format!("login:account:{identifier}");
    let limits = &state.limits;
    // Each attempt reserves its hits before the password check, so concurrent requests cannot
    // all pass a stale count; a successful sign-in gives them back.
    let ip_ok = limits.login_ip.check(&ip_key);
    let id_ok = limits.auth.check(&id_key);
    let refund_address = || {
        limits.login_ip.refund(&ip_key);
        limits.auth.refund(&id_key);
    };
    if !ip_ok || !id_ok {
        refund_address();
        return Err(ApiError::RateLimited);
    }

    let row: Option<(Uuid, Option<String>)> = sqlx::query_as(
        "SELECT id, password_hash FROM users
          WHERE (lower(email) = $1 OR lower(username) = $1) AND is_active AND login_enabled",
    )
    .bind(&identifier)
    .fetch_optional(&state.db)
    .await?;

    // The account-wide cap skips addresses this account has signed in from, so a stranger can
    // block new places but never the owner's usual connection.
    // Unknown accounts run the same query (nil id) so timing does not reveal which exist.
    let lookup_id = row.as_ref().map_or(Uuid::nil(), |(id, _)| *id);
    let known = signed_in_from(&state.db, lookup_id, &ip).await? && row.is_some();
    let counted = !known;
    if counted && !limits.login_account.check(&account_key) {
        limits.login_account.refund(&account_key);
        refund_address();
        return Err(ApiError::RateLimited);
    }
    let refund = || {
        refund_address();
        if counted {
            limits.login_account.refund(&account_key);
        }
    };

    let Some((user_id, Some(hash))) = row else {
        password::burn_time(req.password).await;
        return Err(ApiError::InvalidCredentials);
    };
    if !password::verify(req.password, hash).await? {
        return Err(ApiError::InvalidCredentials);
    }
    refund();

    let mut ctx = ctx;
    ctx.actor_id = Some(user_id);
    let mut tx = db::begin(&state.db, &ctx).await?;
    let t = session::create(
        &mut tx,
        user_id,
        ctx.user_agent.as_deref(),
        ctx.ip.as_deref(),
    )
    .await?;
    sqlx::query("UPDATE users SET last_login_at = now() WHERE id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    let user = load_me(&mut tx, user_id).await?;
    tx.commit().await?;

    let (jar, refresh_token) = match req.client {
        ClientKind::Web => (
            with_session_cookies(&state, jar, &t.refresh_token, t.refresh_expires_at),
            None,
        ),
        ClientKind::Mobile => (jar, Some(t.refresh_token)),
    };
    Ok((
        jar,
        Json(TokenResponse {
            access_token: t.access_token,
            access_expires_at: t.access_expires_at,
            refresh_token,
            user,
        }),
    ))
}

#[derive(Deserialize, Default)]
pub struct RefreshRequest {
    /// Mobile clients send the token here; web clients rely on the cookie plus CSRF header.
    pub refresh_token: Option<String>,
}

async fn refresh(
    State(state): State<AppState>,
    Ctx(ctx): Ctx,
    jar: CookieJar,
    headers: HeaderMap,
    body: Option<Json<RefreshRequest>>,
) -> ApiResult<(CookieJar, Json<TokenResponse>)> {
    limited(
        &state,
        format!("refresh:ip:{}", ctx.ip.clone().unwrap_or_default()),
    )?;
    let body = body.map(|Json(b)| b).unwrap_or_default();
    let (token, web) = match body.refresh_token {
        Some(t) => (t, false),
        None => {
            check_csrf(&jar, &headers)?;
            let t = jar
                .get(REFRESH_COOKIE)
                .map(|c| c.value().to_string())
                .ok_or(ApiError::Unauthenticated)?;
            (t, true)
        }
    };

    let mut tx = db::begin(&state.db, &ctx).await?;
    let result = session::rotate(
        &mut tx,
        &token,
        ctx.user_agent.as_deref(),
        ctx.ip.as_deref(),
    )
    .await;
    // Reuse detection revokes the family; that must persist even though the request fails.
    tx.commit().await?;
    let (user_id, t) = result?;

    let user = load_me(&mut *state.db.acquire().await?, user_id).await?;
    let (jar, refresh_token) = if web {
        (
            with_session_cookies(&state, jar, &t.refresh_token, t.refresh_expires_at),
            None,
        )
    } else {
        (jar, Some(t.refresh_token))
    };
    Ok((
        jar,
        Json(TokenResponse {
            access_token: t.access_token,
            access_expires_at: t.access_expires_at,
            refresh_token,
            user,
        }),
    ))
}

async fn logout(
    State(state): State<AppState>,
    Ctx(ctx): Ctx,
    jar: CookieJar,
    headers: HeaderMap,
    body: Option<Json<RefreshRequest>>,
) -> ApiResult<(CookieJar, StatusCode)> {
    let body = body.map(|Json(b)| b).unwrap_or_default();
    let token = match body.refresh_token {
        Some(t) => Some(t),
        None => {
            if jar.get(REFRESH_COOKIE).is_some() {
                check_csrf(&jar, &headers)?;
            }
            jar.get(REFRESH_COOKIE).map(|c| c.value().to_string())
        }
    };
    if let Some(t) = token {
        let mut tx = db::begin(&state.db, &ctx).await?;
        session::revoke_by_refresh(&mut tx, &t).await?;
        tx.commit().await?;
    }
    Ok((clear_session_cookies(jar), StatusCode::NO_CONTENT))
}

async fn me(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<MeDto>> {
    Ok(Json(
        load_me(&mut *state.db.acquire().await?, user.id).await?,
    ))
}

#[derive(Deserialize)]
pub struct PreferencesRequest {
    pub preferred_language: String,
}

async fn update_preferences(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<PreferencesRequest>,
) -> ApiResult<Json<MeDto>> {
    if !matches!(req.preferred_language.as_str(), "en" | "rw") {
        return Err(ApiError::validation(
            "invalid_language",
            "preferred_language",
            "language must be en or rw",
        ));
    }
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    sqlx::query("UPDATE users SET preferred_language = $2::app_language WHERE id = $1")
        .bind(user.id)
        .bind(&req.preferred_language)
        .execute(&mut *tx)
        .await?;
    let me = load_me(&mut tx, user.id).await?;
    tx.commit().await?;
    Ok(Json(me))
}

// Activation & password reset ------------------------------------------------

#[derive(Clone, Copy)]
pub enum TokenPurpose {
    VerifyEmail,
    ResetPassword,
}

impl TokenPurpose {
    fn db(self) -> &'static str {
        match self {
            Self::VerifyEmail => "VERIFY_EMAIL",
            Self::ResetPassword => "RESET_PASSWORD",
        }
    }
}

/// Issues a single-use token, superseding any unused one of the same purpose.
pub async fn issue_auth_token(
    conn: &mut PgConnection,
    user_id: Uuid,
    purpose: TokenPurpose,
) -> ApiResult<String> {
    let ttl = match purpose {
        TokenPurpose::VerifyEmail => Duration::hours(ACTIVATION_TTL_HOURS),
        TokenPurpose::ResetPassword => Duration::hours(RESET_TTL_HOURS),
    };
    sqlx::query(
        "UPDATE auth_tokens SET used_at = now()
          WHERE user_id = $1 AND purpose = $2::auth_token_purpose AND used_at IS NULL",
    )
    .bind(user_id)
    .bind(purpose.db())
    .execute(&mut *conn)
    .await?;
    let token = tokens::generate();
    sqlx::query(
        "INSERT INTO auth_tokens (user_id, purpose, token_hash, expires_at) VALUES ($1, $2::auth_token_purpose, $3, $4)",
    )
    .bind(user_id)
    .bind(purpose.db())
    .bind(tokens::hash(&token))
    .bind(Utc::now() + ttl)
    .execute(&mut *conn)
    .await?;
    Ok(token)
}

/// Creates an activation token and emails the link. Email failure is logged, not fatal:
/// the admin can resend.
pub async fn send_activation(
    state: &AppState,
    conn: &mut PgConnection,
    user_id: Uuid,
) -> ApiResult<()> {
    let (email, lang): (Option<String>, String) =
        sqlx::query_as("SELECT email, preferred_language::text FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_one(&mut *conn)
            .await?;
    let email = email
        .ok_or_else(|| ApiError::validation("email_required", "email", "the user has no email"))?;
    let token = issue_auth_token(conn, user_id, TokenPurpose::VerifyEmail).await?;
    let link = format!(
        "{}/activate?token={token}",
        state.config.app_base_url.trim_end_matches('/')
    );
    deliver(state, templates::activation(&email, &lang, &link));
    Ok(())
}

pub(crate) fn deliver(state: &AppState, email: crate::email::OutgoingEmail) {
    let mailer = state.mailer.clone();
    tokio::spawn(async move {
        if let Err(err) = mailer.send(email).await {
            tracing::error!(error = %err, "email delivery failed");
        }
    });
}

#[derive(Deserialize)]
pub struct TokenPasswordRequest {
    pub token: String,
    pub password: String,
}

/// Consumes a valid token of `purpose` and returns its user, locking the token row.
async fn consume_token(
    conn: &mut PgConnection,
    token: &str,
    purpose: TokenPurpose,
) -> ApiResult<Uuid> {
    let user: Option<Uuid> = sqlx::query_scalar(
        "UPDATE auth_tokens t SET used_at = now()
           FROM users u
          WHERE t.token_hash = $1 AND t.purpose = $2::auth_token_purpose
            AND t.used_at IS NULL AND t.expires_at > now()
            AND u.id = t.user_id AND u.is_active
          RETURNING t.user_id",
    )
    .bind(tokens::hash(token))
    .bind(purpose.db())
    .fetch_optional(conn)
    .await?;
    user.ok_or_else(|| {
        ApiError::validation(
            "token_invalid",
            "token",
            "the link is invalid or has expired",
        )
    })
}

#[derive(Deserialize)]
pub struct LinkAccountRequest {
    pub token: String,
    /// `activate` or `reset`.
    pub purpose: String,
}

/// The sign-in name of a still-valid activation or reset link, without using it up, so the
/// set-password form can name the account for password managers.
async fn link_account(
    State(state): State<AppState>,
    Ctx(ctx): Ctx,
    Json(req): Json<LinkAccountRequest>,
) -> ApiResult<Json<serde_json::Value>> {
    limited(
        &state,
        format!("link:ip:{}", ctx.ip.clone().unwrap_or_default()),
    )?;
    let purpose = match req.purpose.as_str() {
        "activate" => TokenPurpose::VerifyEmail,
        "reset" => TokenPurpose::ResetPassword,
        _ => {
            return Err(ApiError::validation(
                "invalid_purpose",
                "purpose",
                "activate or reset",
            ));
        }
    };
    let account: Option<String> = sqlx::query_scalar(
        "SELECT coalesce(u.email, u.username) FROM auth_tokens t JOIN users u ON u.id = t.user_id
          WHERE t.token_hash = $1 AND t.purpose = $2::auth_token_purpose
            AND t.used_at IS NULL AND t.expires_at > now() AND u.is_active",
    )
    .bind(tokens::hash(&req.token))
    .bind(purpose.db())
    .fetch_optional(&state.db)
    .await?
    .flatten();
    let account = account.ok_or_else(|| {
        ApiError::validation(
            "token_invalid",
            "token",
            "the link is invalid or has expired",
        )
    })?;
    Ok(Json(serde_json::json!({ "account": account })))
}

async fn activate(
    State(state): State<AppState>,
    Ctx(ctx): Ctx,
    Json(req): Json<TokenPasswordRequest>,
) -> ApiResult<StatusCode> {
    limited(
        &state,
        format!("token:ip:{}", ctx.ip.clone().unwrap_or_default()),
    )?;
    password::validate(&req.password)?;
    let hash = password::hash(req.password).await?;
    let mut tx = db::begin(&state.db, &ctx).await?;
    let user_id = consume_token(&mut tx, &req.token, TokenPurpose::VerifyEmail).await?;
    sqlx::query(
        "UPDATE users SET password_hash = $2, email_verified_at = coalesce(email_verified_at, now()), login_enabled = true
          WHERE id = $1",
    )
    .bind(user_id)
    .bind(hash)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct ResetRequest {
    pub email: String,
}

/// Always answers 202 so the response does not reveal whether an account exists.
async fn request_reset(
    State(state): State<AppState>,
    Ctx(ctx): Ctx,
    Json(req): Json<ResetRequest>,
) -> ApiResult<StatusCode> {
    let email = req.email.trim().to_lowercase();
    limited(
        &state,
        format!("reset:ip:{}", ctx.ip.clone().unwrap_or_default()),
    )?;
    limited(&state, format!("reset:email:{email}"))?;
    let user: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT id, preferred_language::text FROM users
          WHERE lower(email) = $1 AND is_active AND login_enabled AND email_verified_at IS NOT NULL",
    )
    .bind(&email)
    .fetch_optional(&state.db)
    .await?;
    if let Some((user_id, lang)) = user {
        let mut tx = db::begin(&state.db, &ctx).await?;
        let token = issue_auth_token(&mut tx, user_id, TokenPurpose::ResetPassword).await?;
        tx.commit().await?;
        let link = format!(
            "{}/reset-password?token={token}",
            state.config.app_base_url.trim_end_matches('/')
        );
        deliver(&state, templates::password_reset(&email, &lang, &link));
    }
    Ok(StatusCode::ACCEPTED)
}

async fn confirm_reset(
    State(state): State<AppState>,
    Ctx(ctx): Ctx,
    Json(req): Json<TokenPasswordRequest>,
) -> ApiResult<StatusCode> {
    limited(
        &state,
        format!("token:ip:{}", ctx.ip.clone().unwrap_or_default()),
    )?;
    password::validate(&req.password)?;
    let hash = password::hash(req.password).await?;
    let mut tx = db::begin(&state.db, &ctx).await?;
    let user_id = consume_token(&mut tx, &req.token, TokenPurpose::ResetPassword).await?;
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(user_id)
        .bind(hash)
        .execute(&mut *tx)
        .await?;
    session::revoke_all_for_user(&mut tx, user_id).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// True when `user_id` signed in within 90 days from the same address (IPv6: same /64).
async fn signed_in_from(db: &sqlx::PgPool, user_id: Uuid, ip_bucket: &str) -> ApiResult<bool> {
    let ips: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT host(ip_address) FROM auth_sessions
          WHERE user_id = $1 AND ip_address IS NOT NULL AND created_at > now() - interval '90 days'
          LIMIT 500",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    Ok(ips
        .iter()
        .any(|ip| super::rate_limit::ip_bucket(ip) == ip_bucket))
}
