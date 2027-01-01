//! The newest Android build of the app: Expo reports finished builds, staff download the latest.

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use uuid::Uuid;

use crate::{
    AppState,
    auth::{AuthUser, Role},
    error::{ApiError, ApiResult},
};

/// The build profile in app/eas.json whose builds staff may install.
const PROFILE: &str = "production";
const DOWNLOAD_PREFIX: &str = "https://expo.dev/artifacts/";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/app-builds/expo", post(build_reported))
        .layer(DefaultBodyLimit::max(64 * 1024))
        .route("/app-builds/latest", get(latest))
}

// Reports from Expo -----------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BuildReport {
    id: Uuid,
    platform: String,
    status: String,
    metadata: BuildMetadata,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BuildMetadata {
    build_profile: Option<String>,
}

/// The fields Expo sends only, or only reliably, for a finished build.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FinishedBuild {
    artifacts: Artifacts,
    metadata: FinishedMetadata,
    completed_at: DateTime<Utc>,
    expiration_date: DateTime<Utc>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Artifacts {
    build_url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FinishedMetadata {
    app_version: String,
    app_build_version: String,
}

/// Expo signs the body with the shared secret: `expo-signature: sha1=<hex HMAC-SHA1>`.
fn signed_by_expo(secret: &str, headers: &HeaderMap, body: &[u8]) -> bool {
    let Some(signature) = headers
        .get("expo-signature")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("sha1="))
        .and_then(|v| hex::decode(v).ok())
    else {
        return false;
    };
    Hmac::<Sha1>::new_from_slice(secret.as_bytes())
        .is_ok_and(|mac| mac.chain_update(body).verify_slice(&signature).is_ok())
}

async fn build_reported(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<StatusCode> {
    let secret = state
        .config
        .expo_webhook_secret
        .as_deref()
        .ok_or(ApiError::NotFound)?;
    if !signed_by_expo(secret, &headers, &body) {
        return Err(ApiError::Unauthenticated);
    }
    let invalid = |e: serde_json::Error| {
        tracing::error!(error = %e, "build report from Expo not understood");
        ApiError::validation("invalid_build", "body", "not a build report")
    };
    let report: BuildReport = serde_json::from_slice(&body).map_err(invalid)?;
    if report.platform != "android" || report.metadata.build_profile.as_deref() != Some(PROFILE) {
        return Ok(StatusCode::NO_CONTENT);
    }
    if report.status != "finished" {
        tracing::warn!(build = %report.id, status = report.status, "Android build did not finish");
        return Ok(StatusCode::NO_CONTENT);
    }
    let build: FinishedBuild = serde_json::from_slice(&body).map_err(invalid)?;
    if !build.artifacts.build_url.starts_with(DOWNLOAD_PREFIX) {
        return Err(ApiError::validation(
            "invalid_build",
            "artifacts.buildUrl",
            "must be a download on expo.dev",
        ));
    }
    // Expo repeats a report it got no answer to.
    sqlx::query(
        "INSERT INTO app_builds (id, version, build_number, download_url, finished_at, expires_at)
         VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (id) DO NOTHING",
    )
    .bind(report.id)
    .bind(&build.metadata.app_version)
    .bind(&build.metadata.app_build_version)
    .bind(&build.artifacts.build_url)
    .bind(build.completed_at)
    .bind(build.expiration_date)
    .execute(&state.db)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

// Reading ---------------------------------------------------------------------

#[derive(Serialize, sqlx::FromRow)]
struct AppBuild {
    version: String,
    build_number: String,
    /// Empty once Expo has deleted the file.
    download_url: Option<String>,
    finished_at: DateTime<Utc>,
}

/// The newest build, or null before the first one.
async fn latest(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<Option<AppBuild>>> {
    user.require(&[Role::Admin, Role::StoreManager, Role::Marketer])?;
    let build = sqlx::query_as(
        "SELECT version, build_number, finished_at,
                CASE WHEN expires_at > now() THEN download_url END AS download_url
           FROM app_builds ORDER BY finished_at DESC LIMIT 1",
    )
    .fetch_optional(&state.db)
    .await?;
    Ok(Json(build))
}
