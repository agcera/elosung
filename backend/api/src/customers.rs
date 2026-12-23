//! Customer profiles and customer logins. A profile can transact without a login; adding a
//! verified email later activates a CUSTOMER login linked to the same profile.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{
    AppState,
    auth::{AuthUser, Role, routes::send_activation},
    db,
    error::{ApiError, ApiResult},
    pagination::{Page, PageParams, like},
};

const READERS: &[Role] = &[Role::Admin, Role::StoreManager, Role::Marketer];
const EDITORS: &[Role] = &[Role::Admin, Role::StoreManager];

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/customers", get(list).post(create))
        .route("/customers/{id}", get(get_one).patch(update))
        .route("/customers/{id}/invite", post(invite))
        .route("/me/customer", get(me))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct CustomerDto {
    pub id: Uuid,
    pub full_name: String,
    pub company_name: Option<String>,
    pub phone: String,
    pub tin: Option<String>,
    pub location: Option<String>,
    pub email: Option<String>,
    pub is_active: bool,
    /// NONE, INVITED (activation pending) or ACTIVE.
    pub login_status: String,
    pub created_at: DateTime<Utc>,
    /// Balance over every store; not shown to marketers.
    pub debt: Option<Decimal>,
}

const SELECT_CUSTOMER: &str = "
    SELECT c.id, c.full_name, c.company_name, c.phone, c.tin, c.location, c.email, c.is_active, c.created_at,
           CASE WHEN u.id IS NULL THEN 'NONE' WHEN u.login_enabled THEN 'ACTIVE' ELSE 'INVITED' END AS login_status,
           (SELECT coalesce(sum(ib.balance), 0) FROM invoice_balances ib WHERE ib.customer_id = c.id)::numeric(18,2) AS debt
      FROM customers c LEFT JOIN users u ON u.id = c.user_id";

#[derive(Deserialize, Clone, Default)]
pub struct CustomerInput {
    pub full_name: Option<String>,
    pub company_name: Option<String>,
    pub phone: Option<String>,
    pub tin: Option<String>,
    pub location: Option<String>,
    pub email: Option<String>,
    pub is_active: Option<bool>,
}

fn clean(v: &Option<String>) -> Option<String> {
    v.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn clean_email(v: &Option<String>) -> ApiResult<Option<String>> {
    match clean(v).map(|e| e.to_lowercase()) {
        Some(e)
            if e.split_once('@')
                .is_some_and(|(l, d)| !l.is_empty() && d.contains('.') && !d.starts_with('.'))
                && !e.contains(char::is_whitespace) =>
        {
            Ok(Some(e))
        }
        Some(_) => Err(ApiError::validation(
            "invalid_email",
            "email",
            "enter a valid email address",
        )),
        None => Ok(None),
    }
}

pub async fn load(conn: &mut PgConnection, id: Uuid) -> ApiResult<CustomerDto> {
    let dto: Option<CustomerDto> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_CUSTOMER} WHERE c.id = $1"
    )))
    .bind(id)
    .fetch_optional(conn)
    .await?;
    dto.ok_or(ApiError::NotFound)
}

/// Inserts a profile inside the caller's transaction. Used by the customer screen and by
/// proforma issuing, where marketers register customers.
pub async fn insert(
    conn: &mut PgConnection,
    req: &CustomerInput,
    registered_by: Uuid,
) -> ApiResult<Uuid> {
    let full_name = clean(&req.full_name)
        .ok_or_else(|| ApiError::validation("required", "full_name", "contact name is required"))?;
    let phone = clean(&req.phone)
        .ok_or_else(|| ApiError::validation("required", "phone", "phone is required"))?;
    let id = sqlx::query_scalar(
        "INSERT INTO customers (full_name, company_name, phone, tin, location, email, registered_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
    )
    .bind(full_name)
    .bind(clean(&req.company_name))
    .bind(phone)
    .bind(clean(&req.tin))
    .bind(clean(&req.location))
    .bind(clean_email(&req.email)?)
    .bind(registered_by)
    .fetch_one(conn)
    .await?;
    Ok(id)
}

#[derive(Deserialize)]
pub struct ListQuery {
    /// Matches name, company, phone, TIN or email.
    pub q: Option<String>,
    /// First letter of the name the list is sorted by.
    pub letter: Option<char>,
    pub with_debt: Option<bool>,
    pub include_inactive: Option<bool>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<ListQuery>,
) -> ApiResult<Json<Page<CustomerDto>>> {
    user.require(READERS)?;
    let pg = PageParams {
        page: f.page,
        per_page: f.per_page,
    };
    let with_debt = f.with_debt.unwrap_or(false);
    if with_debt {
        user.require(EDITORS)?;
    }
    let letter = f.letter.map(|l| l.to_lowercase().to_string());
    let search = like(&f.q);
    let filter = "WHERE (c.is_active OR $1)
                    AND ($2::text IS NULL OR lower(c.full_name) LIKE $2 OR lower(coalesce(c.company_name, '')) LIKE $2
                         OR c.phone LIKE $2 OR lower(coalesce(c.tin, '')) LIKE $2 OR lower(coalesce(c.email, '')) LIKE $2)
                    AND ($3::text IS NULL OR left(lower(coalesce(c.company_name, c.full_name)), 1) = $3)
                    AND (NOT $4 OR EXISTS (SELECT 1 FROM invoice_balances ib WHERE ib.customer_id = c.id AND ib.balance > 0))";
    let inactive = f.include_inactive.unwrap_or(false) && user.is_admin();
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM customers c {filter}"
    )))
    .bind(inactive)
    .bind(&search)
    .bind(&letter)
    .bind(with_debt)
    .fetch_one(&state.db)
    .await?;
    let mut items: Vec<CustomerDto> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_CUSTOMER} {filter} ORDER BY lower(coalesce(c.company_name, c.full_name)), lower(c.full_name) LIMIT $5 OFFSET $6"
    )))
    .bind(inactive)
    .bind(&search)
    .bind(&letter)
    .bind(with_debt)
    .bind(pg.per_page())
    .bind(pg.offset())
    .fetch_all(&state.db)
    .await?;
    if user.role == Role::Marketer {
        items.iter_mut().for_each(|c| c.debt = None);
    }
    Ok(Json(pg.wrap(items, total)))
}

async fn get_one(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<CustomerDto>> {
    user.require(READERS)?;
    let mut dto = load(&mut *state.db.acquire().await?, id).await?;
    if user.role == Role::Marketer {
        dto.debt = None;
    }
    Ok(Json(dto))
}

/// Marketers register customers only while issuing a proforma (see `proformas`).
async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CustomerInput>,
) -> ApiResult<(StatusCode, Json<CustomerDto>)> {
    user.require(EDITORS)?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let id = insert(&mut tx, &req, user.id).await?;
    let dto = load(&mut tx, id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(dto)))
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<CustomerInput>,
) -> ApiResult<Json<CustomerDto>> {
    user.require(EDITORS)?;
    if req.is_active.is_some() && !user.is_admin() {
        return Err(ApiError::Forbidden);
    }
    if req.full_name.as_ref().is_some_and(|n| n.trim().is_empty()) {
        return Err(ApiError::validation(
            "required",
            "full_name",
            "contact name is required",
        ));
    }
    if req.phone.as_ref().is_some_and(|p| p.trim().is_empty()) {
        return Err(ApiError::validation(
            "required",
            "phone",
            "phone is required",
        ));
    }
    let email = clean_email(&req.email)?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let row: Option<(Option<String>, Option<Uuid>)> =
        sqlx::query_as("SELECT email, user_id FROM customers WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    let (old_email, user_id) = row.ok_or(ApiError::NotFound)?;

    if let (Some(new), Some(login)) = (&email, user_id)
        && Some(new) != old_email.as_ref()
    {
        let active: bool = sqlx::query_scalar("SELECT login_enabled FROM users WHERE id = $1")
            .bind(login)
            .fetch_one(&mut *tx)
            .await?;
        if active {
            return Err(ApiError::conflict(
                "email_locked",
                "the email of an activated customer login cannot be changed here",
            ));
        }
        // Pending invitation: move it to the new address; the old link stops working.
        sqlx::query("UPDATE users SET email = $2 WHERE id = $1")
            .bind(login)
            .bind(new)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE auth_tokens SET used_at = now() WHERE user_id = $1 AND used_at IS NULL",
        )
        .bind(login)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(
        "UPDATE customers SET full_name = coalesce($2, full_name), company_name = coalesce($3, company_name),
                phone = coalesce($4, phone), tin = coalesce($5, tin), location = coalesce($6, location),
                email = coalesce($7, email), is_active = coalesce($8, is_active)
          WHERE id = $1",
    )
    .bind(id)
    .bind(clean(&req.full_name))
    .bind(clean(&req.company_name))
    .bind(clean(&req.phone))
    .bind(clean(&req.tin))
    .bind(clean(&req.location))
    .bind(&email)
    .bind(req.is_active)
    .execute(&mut *tx)
    .await?;
    if req.is_active == Some(false)
        && let Some(login) = user_id
    {
        sqlx::query("UPDATE users SET is_active = false WHERE id = $1")
            .bind(login)
            .execute(&mut *tx)
            .await?;
        crate::auth::session::revoke_all_for_user(&mut tx, login).await?;
    }
    let dto = load(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

/// Creates (or re-sends) the customer's login invitation to the profile email.
async fn invite(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<CustomerDto>> {
    user.require(EDITORS)?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    type InviteRow = (String, String, Option<String>, Option<Uuid>, bool);
    let row: Option<InviteRow> = sqlx::query_as(
        "SELECT full_name, phone, email, user_id, is_active FROM customers WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let (full_name, phone, email, user_id, active) = row.ok_or(ApiError::NotFound)?;
    if !active {
        return Err(ApiError::conflict(
            "customer_inactive",
            "the customer is inactive",
        ));
    }
    let email = email.ok_or_else(|| {
        ApiError::validation(
            "email_required",
            "email",
            "add the customer's email before inviting",
        )
    })?;
    let login = match user_id {
        Some(login) => {
            let enabled: bool = sqlx::query_scalar("SELECT login_enabled FROM users WHERE id = $1")
                .bind(login)
                .fetch_one(&mut *tx)
                .await?;
            if enabled {
                return Err(ApiError::conflict(
                    "already_active",
                    "this customer can already sign in",
                ));
            }
            login
        }
        None => {
            let login: Uuid = sqlx::query_scalar(
                "INSERT INTO users (role, full_name, email, phone, created_by) VALUES ('CUSTOMER', $1, $2, $3, $4)
                 RETURNING id",
            )
            .bind(&full_name)
            .bind(&email)
            .bind(&phone)
            .bind(user.id)
            .fetch_one(&mut *tx)
            .await?;
            sqlx::query("UPDATE customers SET user_id = $2 WHERE id = $1")
                .bind(id)
                .bind(login)
                .execute(&mut *tx)
                .await?;
            login
        }
    };
    send_activation(&state, &mut tx, login).await?;
    let dto = load(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

/// The signed-in customer's own profile.
async fn me(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<CustomerDto>> {
    user.require(&[Role::Customer])?;
    let id: Option<Uuid> = sqlx::query_scalar("SELECT id FROM customers WHERE user_id = $1")
        .bind(user.id)
        .fetch_optional(&state.db)
        .await?;
    let id = id.ok_or(ApiError::NotFound)?;
    Ok(Json(load(&mut *state.db.acquire().await?, id).await?))
}
