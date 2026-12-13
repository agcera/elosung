//! Store expenses and their categories. Expenses post at once; only an admin can void one.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, patch, post},
};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{
    AppState,
    auth::{AuthUser, Role},
    db,
    error::{ApiError, ApiResult},
    pagination::{Page, PageParams, like},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/expense-categories",
            get(list_categories).post(create_category),
        )
        .route("/expense-categories/{id}", patch(update_category))
        .route("/expenses", get(list).post(create))
        .route("/expenses/{id}", get(get_one))
        .route("/expenses/{id}/void", post(void))
}

const RECORDERS: &[Role] = &[Role::Admin, Role::StoreManager];

#[derive(Serialize, sqlx::FromRow)]
pub struct CategoryDto {
    pub id: Uuid,
    pub name_en: String,
    pub name_rw: String,
    pub is_active: bool,
}

#[derive(Deserialize)]
pub struct ListCategories {
    pub include_inactive: Option<bool>,
}

async fn list_categories(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<ListCategories>,
) -> ApiResult<Json<Vec<CategoryDto>>> {
    user.require(RECORDERS)?;
    let all = f.include_inactive.unwrap_or(false) && user.is_admin();
    Ok(Json(
        sqlx::query_as(
            "SELECT id, name_en, name_rw, is_active FROM expense_categories
              WHERE $1 OR is_active ORDER BY lower(name_en)",
        )
        .bind(all)
        .fetch_all(&state.db)
        .await?,
    ))
}

#[derive(Deserialize)]
pub struct CategoryInput {
    pub name_en: Option<String>,
    pub name_rw: Option<String>,
    pub is_active: Option<bool>,
}

fn name(v: &Option<String>, field: &'static str) -> ApiResult<Option<String>> {
    match v.as_deref().map(str::trim) {
        Some("") => Err(ApiError::validation(
            "required",
            field,
            "a name is required",
        )),
        Some(s) if s.chars().count() > 80 => Err(ApiError::validation(
            "too_long",
            field,
            "at most 80 characters",
        )),
        other => Ok(other.map(str::to_string)),
    }
}

async fn create_category(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CategoryInput>,
) -> ApiResult<(StatusCode, Json<CategoryDto>)> {
    user.require(&[Role::Admin])?;
    let en = name(&req.name_en, "name_en")?
        .ok_or_else(|| ApiError::validation("required", "name_en", "a name is required"))?;
    let rw = name(&req.name_rw, "name_rw")?
        .ok_or_else(|| ApiError::validation("required", "name_rw", "a name is required"))?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let dto = sqlx::query_as(
        "INSERT INTO expense_categories (name_en, name_rw) VALUES ($1, $2) RETURNING id, name_en, name_rw, is_active",
    )
    .bind(en)
    .bind(rw)
    .fetch_one(&mut *tx)
    .await
    .map_err(duplicate_name)?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(dto)))
}

fn duplicate_name(e: sqlx::Error) -> ApiError {
    match &e {
        sqlx::Error::Database(d) if d.constraint() == Some("expense_categories_name_en_key") => {
            ApiError::conflict("duplicate_name", "a category with this name exists")
        }
        _ => e.into(),
    }
}

async fn update_category(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<CategoryInput>,
) -> ApiResult<Json<CategoryDto>> {
    user.require(&[Role::Admin])?;
    let en = name(&req.name_en, "name_en")?;
    let rw = name(&req.name_rw, "name_rw")?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let dto: Option<CategoryDto> = sqlx::query_as(
        "UPDATE expense_categories SET name_en = coalesce($2, name_en), name_rw = coalesce($3, name_rw),
                is_active = coalesce($4, is_active), updated_at = now()
          WHERE id = $1 RETURNING id, name_en, name_rw, is_active",
    )
    .bind(id)
    .bind(en)
    .bind(rw)
    .bind(req.is_active)
    .fetch_optional(&mut *tx)
    .await
    .map_err(duplicate_name)?;
    let dto = dto.ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    Ok(Json(dto))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct ExpenseDto {
    pub id: Uuid,
    pub number: String,
    pub store_id: Uuid,
    pub store_name: String,
    pub category_id: Uuid,
    pub category_en: String,
    pub category_rw: String,
    pub amount: Decimal,
    pub expense_date: NaiveDate,
    pub description: String,
    pub status: String,
    pub recorded_by: Uuid,
    pub recorded_by_name: String,
    pub created_at: DateTime<Utc>,
    pub voided_at: Option<DateTime<Utc>>,
    pub void_reason: Option<String>,
}

const SELECT_EXPENSE: &str = "
    SELECT e.id, e.number, e.store_id, s.name AS store_name, e.category_id, c.name_en AS category_en,
           c.name_rw AS category_rw, e.amount, e.expense_date, e.description, e.status::text AS status,
           e.recorded_by, u.full_name AS recorded_by_name, e.created_at, e.voided_at, e.void_reason
      FROM expenses e
      JOIN stores s ON s.id = e.store_id
      JOIN expense_categories c ON c.id = e.category_id
      JOIN users u ON u.id = e.recorded_by";

async fn load(conn: &mut PgConnection, id: Uuid) -> ApiResult<ExpenseDto> {
    let dto: Option<ExpenseDto> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_EXPENSE} WHERE e.id = $1"
    )))
    .bind(id)
    .fetch_optional(conn)
    .await?;
    dto.ok_or(ApiError::NotFound)
}

#[derive(Deserialize)]
pub struct ExpenseInput {
    /// Required for admins; managers record for their own store.
    pub store_id: Option<Uuid>,
    pub category_id: Uuid,
    pub amount: Decimal,
    /// Defaults to today (Kigali); cannot be in the future.
    pub expense_date: Option<NaiveDate>,
    pub description: String,
}

fn kigali_today() -> NaiveDate {
    (Utc::now() + chrono::Duration::hours(2)).date_naive()
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<ExpenseInput>,
) -> ApiResult<(StatusCode, Json<ExpenseDto>)> {
    user.require(RECORDERS)?;
    let store = match user.role {
        Role::Admin => req
            .store_id
            .ok_or_else(|| ApiError::validation("required", "store_id", "choose the store"))?,
        _ => {
            let own = user.store_id.ok_or(ApiError::Forbidden)?;
            if req.store_id.is_some_and(|s| s != own) {
                return Err(ApiError::Forbidden);
            }
            own
        }
    };
    if req.amount <= Decimal::ZERO || req.amount.scale() > 2 {
        return Err(ApiError::validation(
            "invalid_amount",
            "amount",
            "a positive amount with at most 2 decimals",
        ));
    }
    let date = req.expense_date.unwrap_or_else(kigali_today);
    if date > kigali_today() {
        return Err(ApiError::validation(
            "future_date",
            "expense_date",
            "the date cannot be in the future",
        ));
    }
    let description = req.description.trim();
    if description.is_empty() {
        return Err(ApiError::validation(
            "required",
            "description",
            "describe the expense",
        ));
    }
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let active: Option<bool> =
        sqlx::query_scalar("SELECT is_active FROM expense_categories WHERE id = $1")
            .bind(req.category_id)
            .fetch_optional(&mut *tx)
            .await?;
    if active != Some(true) {
        return Err(ApiError::validation(
            "category_not_found",
            "category_id",
            "category does not exist or is inactive",
        ));
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO expenses (number, store_id, category_id, amount, expense_date, description, recorded_by)
         VALUES (next_document_number('EXP'), $1, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(store)
    .bind(req.category_id)
    .bind(req.amount)
    .bind(date)
    .bind(description)
    .bind(user.id)
    .fetch_one(&mut *tx)
    .await?;
    let dto = load(&mut tx, id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(dto)))
}

async fn get_one(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ExpenseDto>> {
    user.require(RECORDERS)?;
    let dto = load(&mut *state.db.acquire().await?, id).await?;
    if !user.is_admin() && user.store_id != Some(dto.store_id) {
        return Err(ApiError::NotFound);
    }
    Ok(Json(dto))
}

#[derive(Deserialize)]
pub struct VoidInput {
    pub reason: String,
}

async fn void(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<VoidInput>,
) -> ApiResult<Json<ExpenseDto>> {
    user.require(&[Role::Admin])?;
    let reason = req.reason.trim();
    if reason.is_empty() {
        return Err(ApiError::validation(
            "required",
            "reason",
            "a reason is required",
        ));
    }
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let status: Option<String> =
        sqlx::query_scalar("SELECT status::text FROM expenses WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    match status.as_deref() {
        None => return Err(ApiError::NotFound),
        Some("POSTED") => {}
        Some(_) => {
            return Err(ApiError::conflict(
                "not_posted",
                "this expense is already voided",
            ));
        }
    }
    sqlx::query(
        "UPDATE expenses SET status = 'VOIDED', voided_by = $2, voided_at = now(), void_reason = $3 WHERE id = $1",
    )
    .bind(id)
    .bind(user.id)
    .bind(reason)
    .execute(&mut *tx)
    .await?;
    let dto = load(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

#[derive(Deserialize)]
pub struct ListQuery {
    pub store_id: Option<Uuid>,
    pub category_id: Option<Uuid>,
    pub status: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub q: Option<String>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

#[derive(Serialize)]
pub struct ExpensePage {
    #[serde(flatten)]
    pub page: Page<ExpenseDto>,
    /// Sum of posted (not voided) expenses matching the filter.
    pub posted_total: Decimal,
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<ListQuery>,
) -> ApiResult<Json<ExpensePage>> {
    user.require(RECORDERS)?;
    let store = user.store_filter(f.store_id)?;
    let pg = PageParams {
        page: f.page,
        per_page: f.per_page,
    };
    let search = like(&f.q);
    let filter = "WHERE ($1::uuid IS NULL OR e.store_id = $1)
                    AND ($2::uuid IS NULL OR e.category_id = $2)
                    AND ($3::text IS NULL OR e.status::text = $3)
                    AND ($4::date IS NULL OR e.expense_date >= $4)
                    AND ($5::date IS NULL OR e.expense_date <= $5)
                    AND ($6::text IS NULL OR lower(e.number) LIKE $6 OR lower(e.description) LIKE $6)";
    let (total, posted_total): (i64, Option<Decimal>) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT count(*), sum(e.amount) FILTER (WHERE e.status = 'POSTED') FROM expenses e {filter}"
    )))
    .bind(store)
    .bind(f.category_id)
    .bind(&f.status)
    .bind(f.from)
    .bind(f.to)
    .bind(&search)
    .fetch_one(&state.db)
    .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_EXPENSE} {filter} ORDER BY e.expense_date DESC, e.number DESC LIMIT $7 OFFSET $8"
    )))
    .bind(store)
    .bind(f.category_id)
    .bind(&f.status)
    .bind(f.from)
    .bind(f.to)
    .bind(&search)
    .bind(pg.per_page())
    .bind(pg.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(ExpensePage {
        page: pg.wrap(items, total),
        posted_total: posted_total.unwrap_or_default(),
    }))
}
