//! `Idempotency-Key` support for posting endpoints. The key row is written inside the same
//! transaction as the work, so a failed attempt leaves no key behind and a concurrent retry
//! waits on the unique index until the first attempt commits.

use axum::http::{HeaderMap, StatusCode};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

pub const HEADER: &str = "idempotency-key";

pub fn key(headers: &HeaderMap) -> ApiResult<Option<String>> {
    match headers.get(HEADER).map(|v| v.to_str()) {
        None => Ok(None),
        Some(Ok(k)) if (8..=128).contains(&k.len()) => Ok(Some(k.to_string())),
        Some(_) => Err(ApiError::validation(
            "invalid_idempotency_key",
            "Idempotency-Key",
            "the key must be 8–128 characters",
        )),
    }
}

pub enum Begin {
    /// First attempt: do the work, then call [`finish`].
    Proceed,
    /// Same key and request seen before: return this stored response.
    Replay(StatusCode, Value),
}

fn hash(endpoint: &str, body: &impl Serialize) -> String {
    let json = serde_json::to_string(body).unwrap_or_default();
    hex::encode(Sha256::digest(format!("{endpoint}\n{json}").as_bytes()))
}

pub async fn begin(
    conn: &mut PgConnection,
    user: Uuid,
    key: &str,
    endpoint: &str,
    body: &impl Serialize,
) -> ApiResult<Begin> {
    let request_hash = hash(endpoint, body);
    let inserted = sqlx::query(
        "INSERT INTO idempotency_keys (user_id, key, endpoint, request_hash) VALUES ($1, $2, $3, $4)
         ON CONFLICT (user_id, key) DO NOTHING",
    )
    .bind(user)
    .bind(key)
    .bind(endpoint)
    .bind(&request_hash)
    .execute(&mut *conn)
    .await?;
    if inserted.rows_affected() == 1 {
        return Ok(Begin::Proceed);
    }
    let (stored_endpoint, stored_hash, code, body): (String, String, Option<i16>, Option<Value>) =
        sqlx::query_as(
            "SELECT endpoint, request_hash, response_code, response_body FROM idempotency_keys
          WHERE user_id = $1 AND key = $2",
        )
        .bind(user)
        .bind(key)
        .fetch_one(&mut *conn)
        .await?;
    if stored_endpoint != endpoint || stored_hash != request_hash {
        return Err(ApiError::validation(
            "idempotency_mismatch",
            "Idempotency-Key",
            "this key was already used for a different request",
        ));
    }
    match (code, body) {
        (Some(c), Some(b)) => Ok(Begin::Replay(
            StatusCode::from_u16(c as u16).unwrap_or(StatusCode::OK),
            b,
        )),
        _ => Err(ApiError::conflict(
            "request_in_progress",
            "the same request is still being processed",
        )),
    }
}

pub async fn finish(
    conn: &mut PgConnection,
    user: Uuid,
    key: &str,
    status: StatusCode,
    body: &impl Serialize,
) -> ApiResult<()> {
    let body = serde_json::to_value(body).map_err(anyhow::Error::from)?;
    sqlx::query("UPDATE idempotency_keys SET response_code = $3, response_body = $4 WHERE user_id = $1 AND key = $2")
        .bind(user)
        .bind(key)
        .bind(status.as_u16() as i16)
        .bind(body)
        .execute(conn)
        .await?;
    Ok(())
}
