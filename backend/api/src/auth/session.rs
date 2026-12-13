use chrono::{DateTime, Duration, Utc};
use sqlx::PgConnection;
use uuid::Uuid;

use super::tokens;
use crate::error::{ApiError, ApiResult};

pub const ACCESS_TTL_MINUTES: i64 = 15;
pub const REFRESH_TTL_DAYS: i64 = 30;

pub struct IssuedTokens {
    pub access_token: String,
    pub access_expires_at: DateTime<Utc>,
    pub refresh_token: String,
    pub refresh_expires_at: DateTime<Utc>,
}

fn issue() -> IssuedTokens {
    let now = Utc::now();
    IssuedTokens {
        access_token: tokens::generate(),
        access_expires_at: now + Duration::minutes(ACCESS_TTL_MINUTES),
        refresh_token: tokens::generate(),
        refresh_expires_at: now + Duration::days(REFRESH_TTL_DAYS),
    }
}

async fn insert(
    conn: &mut PgConnection,
    user_id: Uuid,
    family_id: Uuid,
    t: &IssuedTokens,
    user_agent: Option<&str>,
    ip: Option<&str>,
) -> ApiResult<Uuid> {
    Ok(sqlx::query_scalar(
        "INSERT INTO auth_sessions
            (user_id, family_id, refresh_token_hash, expires_at, access_token_hash, access_expires_at, user_agent, ip_address)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8::inet)
         RETURNING id",
    )
    .bind(user_id)
    .bind(family_id)
    .bind(tokens::hash(&t.refresh_token))
    .bind(t.refresh_expires_at)
    .bind(tokens::hash(&t.access_token))
    .bind(t.access_expires_at)
    .bind(user_agent)
    .bind(ip)
    .fetch_one(conn)
    .await?)
}

pub async fn create(
    conn: &mut PgConnection,
    user_id: Uuid,
    user_agent: Option<&str>,
    ip: Option<&str>,
) -> ApiResult<IssuedTokens> {
    let t = issue();
    insert(conn, user_id, Uuid::now_v7(), &t, user_agent, ip).await?;
    Ok(t)
}

/// Exchanges a refresh token for a new pair. Presenting an already-rotated token
/// revokes the whole session family (token theft signal).
pub async fn rotate(
    conn: &mut PgConnection,
    refresh_token: &str,
    user_agent: Option<&str>,
    ip: Option<&str>,
) -> ApiResult<(Uuid, IssuedTokens)> {
    type SessionRow = (Uuid, Uuid, Uuid, Option<DateTime<Utc>>, DateTime<Utc>, bool);
    let row: Option<SessionRow> = sqlx::query_as(
        "SELECT s.id, s.user_id, s.family_id, s.revoked_at, s.expires_at, (u.is_active AND u.login_enabled)
           FROM auth_sessions s JOIN users u ON u.id = s.user_id
          WHERE s.refresh_token_hash = $1
          FOR UPDATE OF s",
    )
    .bind(tokens::hash(refresh_token))
    .fetch_optional(&mut *conn)
    .await?;

    let Some((session_id, user_id, family_id, revoked_at, expires_at, user_ok)) = row else {
        return Err(ApiError::Unauthenticated);
    };
    if revoked_at.is_some() {
        revoke_family(conn, family_id).await?;
        tracing::warn!(%user_id, %family_id, "refresh token reuse detected; session family revoked");
        return Err(ApiError::Unauthenticated);
    }
    if expires_at <= Utc::now() || !user_ok {
        return Err(ApiError::Unauthenticated);
    }

    let t = issue();
    let new_id = insert(conn, user_id, family_id, &t, user_agent, ip).await?;
    sqlx::query(
        "UPDATE auth_sessions
            SET revoked_at = now(), replaced_by = $2, access_token_hash = NULL, access_expires_at = NULL
          WHERE id = $1",
    )
    .bind(session_id)
    .bind(new_id)
    .execute(&mut *conn)
    .await?;
    Ok((user_id, t))
}

pub async fn revoke_family(conn: &mut PgConnection, family_id: Uuid) -> ApiResult<()> {
    sqlx::query(
        "UPDATE auth_sessions
            SET revoked_at = coalesce(revoked_at, now()), access_token_hash = NULL, access_expires_at = NULL
          WHERE family_id = $1 AND (revoked_at IS NULL OR access_token_hash IS NOT NULL)",
    )
    .bind(family_id)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn revoke_by_refresh(conn: &mut PgConnection, refresh_token: &str) -> ApiResult<()> {
    let family: Option<Uuid> =
        sqlx::query_scalar("SELECT family_id FROM auth_sessions WHERE refresh_token_hash = $1")
            .bind(tokens::hash(refresh_token))
            .fetch_optional(&mut *conn)
            .await?;
    if let Some(f) = family {
        revoke_family(conn, f).await?;
    }
    Ok(())
}

pub async fn revoke_all_for_user(conn: &mut PgConnection, user_id: Uuid) -> ApiResult<()> {
    sqlx::query(
        "UPDATE auth_sessions
            SET revoked_at = coalesce(revoked_at, now()), access_token_hash = NULL, access_expires_at = NULL
          WHERE user_id = $1 AND (revoked_at IS NULL OR access_token_hash IS NOT NULL)",
    )
    .bind(user_id)
    .execute(conn)
    .await?;
    Ok(())
}
