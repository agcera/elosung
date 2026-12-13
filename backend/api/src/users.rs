//! Staff account administration (admin only). Customers are managed with customer profiles.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    AppState,
    auth::{AuthUser, Role, routes::send_activation, session},
    db,
    error::{ApiError, ApiResult},
    pagination::{Page, PageParams, like},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", get(get_one).patch(update))
        .route("/{id}/resend-activation", post(resend_activation))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct UserDto {
    pub id: Uuid,
    pub role: Role,
    pub full_name: String,
    pub email: Option<String>,
    pub username: Option<String>,
    pub phone: Option<String>,
    pub store_id: Option<Uuid>,
    pub is_active: bool,
    pub login_enabled: bool,
    pub email_verified_at: Option<DateTime<Utc>>,
    pub last_login_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

const SELECT_USER: &str =
    "SELECT id, role, full_name, email, username, phone, store_id, is_active, login_enabled,
                                  email_verified_at, last_login_at, created_at FROM users";

#[derive(Deserialize)]
pub struct ListQuery {
    pub role: Option<Role>,
    pub q: Option<String>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Page<UserDto>>> {
    user.require(&[Role::Admin])?;
    let pg = PageParams {
        page: q.page,
        per_page: q.per_page,
    };
    let search = like(&q.q);
    let filter = "WHERE role <> 'CUSTOMER'
                    AND ($1::user_role IS NULL OR role = $1)
                    AND ($2::text IS NULL OR lower(full_name) LIKE $2 OR lower(coalesce(email,'')) LIKE $2
                         OR lower(coalesce(username,'')) LIKE $2)";
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM users {filter}"
    )))
    .bind(q.role)
    .bind(&search)
    .fetch_one(&state.db)
    .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_USER} {filter} ORDER BY full_name LIMIT $3 OFFSET $4"
    )))
    .bind(q.role)
    .bind(&search)
    .bind(pg.per_page())
    .bind(pg.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(pg.wrap(items, total)))
}

async fn get_one(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<UserDto>> {
    user.require(&[Role::Admin])?;
    let dto: Option<UserDto> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_USER} WHERE id = $1 AND role <> 'CUSTOMER'"
    )))
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    dto.map(Json).ok_or(ApiError::NotFound)
}

#[derive(Deserialize)]
pub struct CreateUser {
    pub role: Role,
    pub full_name: String,
    pub email: String,
    pub username: Option<String>,
    pub phone: Option<String>,
    pub store_id: Option<Uuid>,
    pub preferred_language: Option<String>,
}

fn check_email(email: &str) -> ApiResult<String> {
    let e = email.trim().to_lowercase();
    let valid = e
        .split_once('@')
        .is_some_and(|(l, d)| !l.is_empty() && d.contains('.') && !d.starts_with('.'))
        && !e.contains(char::is_whitespace);
    if valid {
        Ok(e)
    } else {
        Err(ApiError::validation(
            "invalid_email",
            "email",
            "enter a valid email address",
        ))
    }
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CreateUser>,
) -> ApiResult<(StatusCode, Json<UserDto>)> {
    user.require(&[Role::Admin])?;
    if req.role == Role::Customer {
        return Err(ApiError::validation(
            "invalid_role",
            "role",
            "customers are created from customer profiles",
        ));
    }
    if req.full_name.trim().is_empty() {
        return Err(ApiError::validation(
            "required",
            "full_name",
            "full name is required",
        ));
    }
    if (req.role == Role::StoreManager) != req.store_id.is_some() {
        return Err(ApiError::validation(
            "store_scope",
            "store_id",
            "store managers need exactly one store; other roles none",
        ));
    }
    let email = check_email(&req.email)?;
    let lang = req.preferred_language.as_deref().unwrap_or("en");
    if !matches!(lang, "en" | "rw") {
        return Err(ApiError::validation(
            "invalid_language",
            "preferred_language",
            "language must be en or rw",
        ));
    }
    let username = req
        .username
        .map(|u| u.trim().to_lowercase())
        .filter(|u| !u.is_empty());

    let mut tx = db::begin(&state.db, &user.ctx).await?;
    if let Some(store) = req.store_id {
        let active: Option<bool> = sqlx::query_scalar("SELECT is_active FROM stores WHERE id = $1")
            .bind(store)
            .fetch_optional(&mut *tx)
            .await?;
        if active != Some(true) {
            return Err(ApiError::validation(
                "store_not_found",
                "store_id",
                "store does not exist or is inactive",
            ));
        }
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (role, store_id, full_name, email, username, phone, preferred_language, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7::app_language, $8) RETURNING id",
    )
    .bind(req.role)
    .bind(req.store_id)
    .bind(req.full_name.trim())
    .bind(&email)
    .bind(&username)
    .bind(req.phone.map(|p| p.trim().to_string()).filter(|p| !p.is_empty()))
    .bind(lang)
    .bind(user.id)
    .fetch_one(&mut *tx)
    .await?;
    send_activation(&state, &mut tx, id).await?;
    let dto: UserDto = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_USER} WHERE id = $1")))
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(dto)))
}

#[derive(Deserialize)]
pub struct UpdateUser {
    pub full_name: Option<String>,
    pub phone: Option<String>,
    pub store_id: Option<Uuid>,
    pub is_active: Option<bool>,
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateUser>,
) -> ApiResult<Json<UserDto>> {
    user.require(&[Role::Admin])?;
    if id == user.id && req.is_active == Some(false) {
        return Err(ApiError::conflict(
            "cannot_deactivate_self",
            "you cannot deactivate your own account",
        ));
    }
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let role: Option<Role> = sqlx::query_scalar(
        "SELECT role FROM users WHERE id = $1 AND role <> 'CUSTOMER' FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let role = role.ok_or(ApiError::NotFound)?;
    if req.store_id.is_some() && role != Role::StoreManager {
        return Err(ApiError::validation(
            "store_scope",
            "store_id",
            "only store managers are assigned to a store",
        ));
    }
    if let Some(name) = &req.full_name
        && name.trim().is_empty()
    {
        return Err(ApiError::validation(
            "required",
            "full_name",
            "full name is required",
        ));
    }
    sqlx::query(
        "UPDATE users SET full_name = coalesce($2, full_name), phone = coalesce($3, phone),
                          store_id = coalesce($4, store_id), is_active = coalesce($5, is_active)
          WHERE id = $1",
    )
    .bind(id)
    .bind(req.full_name.map(|n| n.trim().to_string()))
    .bind(req.phone)
    .bind(req.store_id)
    .bind(req.is_active)
    .execute(&mut *tx)
    .await?;
    if req.is_active == Some(false) {
        session::revoke_all_for_user(&mut tx, id).await?;
    }
    let dto: UserDto = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_USER} WHERE id = $1")))
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(dto))
}

async fn resend_activation(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    user.require(&[Role::Admin])?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let pending: Option<bool> = sqlx::query_scalar(
        "SELECT NOT login_enabled FROM users WHERE id = $1 AND role <> 'CUSTOMER' AND is_active",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    match pending {
        None => return Err(ApiError::NotFound),
        Some(false) => {
            return Err(ApiError::conflict(
                "already_active",
                "this account is already activated",
            ));
        }
        Some(true) => {}
    }
    send_activation(&state, &mut tx, id).await?;
    tx.commit().await?;
    Ok(StatusCode::ACCEPTED)
}

/// Creates the first administrator and returns a one-time activation link. Refuses if any admin exists.
pub async fn bootstrap_admin(
    state: &AppState,
    email: &str,
    full_name: &str,
) -> anyhow::Result<String> {
    let email = check_email(email).map_err(|e| anyhow::anyhow!("{e}"))?;
    let ctx = db::RequestContext {
        request_id: format!("bootstrap-{}", Uuid::now_v7()),
        ..Default::default()
    };
    let mut tx = db::begin(&state.db, &ctx).await?;
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE role = 'ADMIN')")
            .fetch_one(&mut *tx)
            .await?;
    if exists {
        anyhow::bail!("an administrator already exists; use the app to add more");
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (role, full_name, email) VALUES ('ADMIN', $1, $2) RETURNING id",
    )
    .bind(full_name.trim())
    .bind(&email)
    .fetch_one(&mut *tx)
    .await?;
    let token = crate::auth::routes::issue_auth_token(
        &mut tx,
        id,
        crate::auth::routes::TokenPurpose::VerifyEmail,
    )
    .await
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    tx.commit().await?;
    Ok(format!(
        "{}/activate?token={token}",
        state.config.app_base_url.trim_end_matches('/')
    ))
}
