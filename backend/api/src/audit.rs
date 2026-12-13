//! Read access to the append-only audit log written by database triggers. Admin only.

use axum::{
    Json, Router,
    extract::{Query, State},
    routing::get,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::{
    AppState,
    auth::{AuthUser, Role},
    error::{ApiError, ApiResult},
    pagination::{Page, PageParams},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/audit", get(list))
        .route("/audit/tables", get(tables))
}

#[derive(Deserialize)]
pub struct AuditQuery {
    pub table: Option<String>,
    pub action: Option<String>,
    pub actor_id: Option<Uuid>,
    pub row_id: Option<String>,
    /// Kigali calendar dates, inclusive.
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct AuditEntry {
    pub id: i64,
    pub occurred_at: DateTime<Utc>,
    pub actor_id: Option<Uuid>,
    pub actor_name: Option<String>,
    pub action: String,
    pub table_name: String,
    pub row_id: Option<String>,
    pub old_values: Option<Value>,
    pub new_values: Option<Value>,
    pub ip_address: Option<String>,
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<AuditQuery>,
) -> ApiResult<Json<Page<AuditEntry>>> {
    user.require(&[Role::Admin])?;
    if let Some(a) = &f.action
        && !["INSERT", "UPDATE", "DELETE"].contains(&a.as_str())
    {
        return Err(ApiError::validation(
            "invalid_action",
            "action",
            "INSERT, UPDATE or DELETE",
        ));
    }
    let pg = PageParams {
        page: f.page,
        per_page: f.per_page,
    };
    // Sign-in sessions and tokens change on every login and refresh; they are listed only when asked for.
    let filter = "WHERE (a.table_name = $1 OR ($1::text IS NULL AND a.table_name NOT IN ('auth_sessions', 'auth_tokens')))
                    AND ($2::text IS NULL OR a.action = $2)
                    AND ($3::uuid IS NULL OR a.actor_id = $3)
                    AND ($4::text IS NULL OR a.row_id = $4)
                    AND ($5::date IS NULL OR a.occurred_at >= ($5::date::timestamp AT TIME ZONE 'Africa/Kigali'))
                    AND ($6::date IS NULL OR a.occurred_at < (($6::date + 1)::timestamp AT TIME ZONE 'Africa/Kigali'))";
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM audit_log a {filter}"
    )))
    .bind(&f.table)
    .bind(&f.action)
    .bind(f.actor_id)
    .bind(&f.row_id)
    .bind(f.from)
    .bind(f.to)
    .fetch_one(&state.db)
    .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT a.id, a.occurred_at, a.actor_id, u.full_name AS actor_name, a.action, a.table_name,
                a.row_id, a.old_values, a.new_values, host(a.ip_address) AS ip_address
           FROM audit_log a LEFT JOIN users u ON u.id = a.actor_id
           {filter}
          ORDER BY a.id DESC LIMIT $7 OFFSET $8"
    )))
    .bind(&f.table)
    .bind(&f.action)
    .bind(f.actor_id)
    .bind(&f.row_id)
    .bind(f.from)
    .bind(f.to)
    .bind(pg.per_page())
    .bind(pg.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(pg.wrap(items, total)))
}

/// Table names that have audit entries, for the filter list.
async fn tables(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Vec<String>>> {
    user.require(&[Role::Admin])?;
    let names = sqlx::query_scalar("SELECT DISTINCT table_name FROM audit_log ORDER BY 1")
        .fetch_all(&state.db)
        .await?;
    Ok(Json(names))
}
