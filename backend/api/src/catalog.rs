//! Stores, categories, products and price history.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::get,
};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    AppState,
    auth::{AuthUser, Role},
    db,
    error::{ApiError, ApiResult},
    pagination::{Page, PageParams, like},
};

const STAFF: &[Role] = &[Role::Admin, Role::StoreManager, Role::Marketer];

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/stores", get(list_stores).post(create_store))
        .route("/stores/{id}", axum::routing::patch(update_store))
        .route("/categories", get(list_categories).post(create_category))
        .route("/categories/{id}", axum::routing::patch(update_category))
        .route("/products", get(list_products).post(create_product))
        .route("/products/{id}", get(get_product).patch(update_product))
        .route("/products/{id}/prices", get(list_prices).post(set_price))
}

fn required(value: &str, field: &'static str) -> ApiResult<String> {
    let v = value.trim();
    if v.is_empty() {
        return Err(ApiError::validation(
            "required",
            field,
            format!("{field} is required"),
        ));
    }
    Ok(v.to_string())
}

fn optional(value: Option<String>) -> Option<String> {
    value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

// Stores -----------------------------------------------------------------------

#[derive(Serialize, sqlx::FromRow)]
pub struct StoreDto {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub location: String,
    pub phone: Option<String>,
    pub store_type: String,
    pub is_active: bool,
}

const SELECT_STORE: &str =
    "SELECT id, code, name, location, phone, store_type::text AS store_type, is_active FROM stores";

/// Admins and marketers see every store; managers see only their own.
async fn list_stores(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<Vec<StoreDto>>> {
    user.require(STAFF)?;
    let own = if user.role == Role::StoreManager {
        user.store_id
    } else {
        None
    };
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_STORE} WHERE $1::uuid IS NULL OR id = $1 ORDER BY store_type, name"
    )))
    .bind(own)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(items))
}

#[derive(Deserialize)]
pub struct CreateStore {
    pub code: String,
    pub name: String,
    pub location: String,
    pub phone: Option<String>,
}

async fn create_store(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CreateStore>,
) -> ApiResult<(StatusCode, Json<StoreDto>)> {
    user.require(&[Role::Admin])?;
    let code = req.code.trim().to_uppercase();
    if !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        || !(2..=16).contains(&code.len())
    {
        return Err(ApiError::validation(
            "invalid_code",
            "code",
            "2–16 letters, digits or dashes",
        ));
    }
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let dto = sqlx::query_as(
        "INSERT INTO stores (code, name, location, phone, store_type) VALUES ($1, $2, $3, $4, 'BRANCH')
         RETURNING id, code, name, location, phone, store_type::text AS store_type, is_active",
    )
    .bind(code)
    .bind(required(&req.name, "name")?)
    .bind(required(&req.location, "location")?)
    .bind(optional(req.phone))
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(dto)))
}

#[derive(Deserialize)]
pub struct UpdateStore {
    pub name: Option<String>,
    pub location: Option<String>,
    pub phone: Option<String>,
    pub is_active: Option<bool>,
}

async fn update_store(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateStore>,
) -> ApiResult<Json<StoreDto>> {
    user.require(&[Role::Admin])?;
    let name = req
        .name
        .as_deref()
        .map(|n| required(n, "name"))
        .transpose()?;
    let location = req
        .location
        .as_deref()
        .map(|l| required(l, "location"))
        .transpose()?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    if req.is_active == Some(false) {
        let is_main: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM stores WHERE id = $1 AND store_type = 'MAIN')",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if is_main {
            return Err(ApiError::conflict(
                "main_store_locked",
                "the main store cannot be deactivated",
            ));
        }
        let has_stock: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM store_stock WHERE store_id = $1 AND quantity > 0)",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if has_stock {
            return Err(ApiError::conflict(
                "store_has_stock",
                "move the store's stock out before deactivating it",
            ));
        }
    }
    let dto: Option<StoreDto> = sqlx::query_as(
        "UPDATE stores SET name = coalesce($2, name), location = coalesce($3, location),
                           phone = coalesce($4, phone), is_active = coalesce($5, is_active)
          WHERE id = $1
         RETURNING id, code, name, location, phone, store_type::text AS store_type, is_active",
    )
    .bind(id)
    .bind(name)
    .bind(location)
    .bind(optional(req.phone))
    .bind(req.is_active)
    .fetch_optional(&mut *tx)
    .await?;
    let dto = dto.ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    Ok(Json(dto))
}

// Categories -------------------------------------------------------------------

#[derive(Serialize, sqlx::FromRow)]
pub struct CategoryDto {
    pub id: Uuid,
    pub name_en: String,
    pub name_rw: String,
    pub description: Option<String>,
    pub is_active: bool,
}

#[derive(Deserialize)]
pub struct ActiveFilter {
    pub include_inactive: Option<bool>,
}

async fn list_categories(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<ActiveFilter>,
) -> ApiResult<Json<Vec<CategoryDto>>> {
    user.require(STAFF)?;
    let items = sqlx::query_as(
        "SELECT id, name_en, name_rw, description, is_active FROM categories
          WHERE is_active OR $1 ORDER BY lower(name_en)",
    )
    .bind(f.include_inactive.unwrap_or(false) && user.is_admin())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(items))
}

#[derive(Deserialize)]
pub struct CategoryInput {
    pub name_en: Option<String>,
    pub name_rw: Option<String>,
    pub description: Option<String>,
    pub is_active: Option<bool>,
}

async fn create_category(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CategoryInput>,
) -> ApiResult<(StatusCode, Json<CategoryDto>)> {
    user.require(&[Role::Admin])?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let dto = sqlx::query_as(
        "INSERT INTO categories (name_en, name_rw, description) VALUES ($1, $2, $3)
         RETURNING id, name_en, name_rw, description, is_active",
    )
    .bind(required(req.name_en.as_deref().unwrap_or(""), "name_en")?)
    .bind(required(req.name_rw.as_deref().unwrap_or(""), "name_rw")?)
    .bind(optional(req.description))
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(dto)))
}

async fn update_category(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<CategoryInput>,
) -> ApiResult<Json<CategoryDto>> {
    user.require(&[Role::Admin])?;
    let name_en = req
        .name_en
        .as_deref()
        .map(|n| required(n, "name_en"))
        .transpose()?;
    let name_rw = req
        .name_rw
        .as_deref()
        .map(|n| required(n, "name_rw"))
        .transpose()?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let dto: Option<CategoryDto> = sqlx::query_as(
        "UPDATE categories SET name_en = coalesce($2, name_en), name_rw = coalesce($3, name_rw),
                               description = coalesce($4, description), is_active = coalesce($5, is_active)
          WHERE id = $1 RETURNING id, name_en, name_rw, description, is_active",
    )
    .bind(id)
    .bind(name_en)
    .bind(name_rw)
    .bind(optional(req.description))
    .bind(req.is_active)
    .fetch_optional(&mut *tx)
    .await?;
    let dto = dto.ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    Ok(Json(dto))
}

// Products ---------------------------------------------------------------------

#[derive(Serialize, sqlx::FromRow)]
pub struct ProductDto {
    pub id: Uuid,
    pub category_id: Uuid,
    pub sku: String,
    pub barcode: Option<String>,
    pub name_en: String,
    pub name_rw: String,
    pub description: Option<String>,
    pub brand: Option<String>,
    pub unit: String,
    pub image_key: Option<String>,
    pub min_stock: Decimal,
    pub is_active: bool,
    pub current_price: Option<Decimal>,
    /// Stock visible to the caller: one store for managers, all active stores otherwise.
    pub quantity: Decimal,
    pub low_stock: bool,
}

/// $1 = store filter (NULL = all active stores).
const SELECT_PRODUCT: &str = "
    SELECT p.id, p.category_id, p.sku, p.barcode, p.name_en, p.name_rw, p.description, p.brand, p.unit,
           p.image_key, p.min_stock, p.is_active, cp.price AS current_price, q.quantity,
           q.quantity < p.min_stock AS low_stock
      FROM products p
      LEFT JOIN LATERAL (
          SELECT price FROM product_prices
           WHERE product_id = p.id AND valid_from <= now() AND (valid_to IS NULL OR valid_to > now())
      ) cp ON true
      CROSS JOIN LATERAL (
          SELECT coalesce(sum(ss.quantity), 0)::numeric(18,3) AS quantity
            FROM store_stock ss
            JOIN batches b ON b.id = ss.batch_id
            JOIN stores st ON st.id = ss.store_id
           WHERE b.product_id = p.id AND st.is_active AND ($1::uuid IS NULL OR ss.store_id = $1)
      ) q";

/// Managers count their own store; admins may pass a store; marketers always see the total.
fn product_store_scope(user: &AuthUser, requested: Option<Uuid>) -> ApiResult<Option<Uuid>> {
    match user.role {
        Role::Marketer => Ok(None),
        _ => user.store_filter(requested),
    }
}

#[derive(Deserialize)]
pub struct ProductQuery {
    pub q: Option<String>,
    pub category_id: Option<Uuid>,
    pub store_id: Option<Uuid>,
    pub low_stock: Option<bool>,
    pub include_inactive: Option<bool>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

async fn list_products(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<ProductQuery>,
) -> ApiResult<Json<Page<ProductDto>>> {
    user.require(STAFF)?;
    let store = product_store_scope(&user, f.store_id)?;
    let pg = PageParams {
        page: f.page,
        per_page: f.per_page,
    };
    let search = like(&f.q);
    let include_inactive = f.include_inactive.unwrap_or(false) && user.is_admin();
    let filter = "WHERE ($2::text IS NULL OR lower(p.name_en) LIKE $2 OR lower(p.name_rw) LIKE $2
                         OR lower(p.sku) LIKE $2 OR lower(coalesce(p.barcode, '')) LIKE $2
                         OR lower(coalesce(p.brand, '')) LIKE $2)
                    AND ($3::uuid IS NULL OR p.category_id = $3)
                    AND (p.is_active OR $4)
                    AND (NOT $5 OR q.quantity < p.min_stock)";
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM ({SELECT_PRODUCT} {filter}) x"
    )))
    .bind(store)
    .bind(&search)
    .bind(f.category_id)
    .bind(include_inactive)
    .bind(f.low_stock.unwrap_or(false))
    .fetch_one(&state.db)
    .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_PRODUCT} {filter} ORDER BY lower(p.name_en) LIMIT $6 OFFSET $7"
    )))
    .bind(store)
    .bind(&search)
    .bind(f.category_id)
    .bind(include_inactive)
    .bind(f.low_stock.unwrap_or(false))
    .bind(pg.per_page())
    .bind(pg.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(pg.wrap(items, total)))
}

#[derive(Deserialize)]
pub struct StoreParam {
    pub store_id: Option<Uuid>,
}

async fn get_product(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Query(f): Query<StoreParam>,
) -> ApiResult<Json<ProductDto>> {
    user.require(STAFF)?;
    let store = product_store_scope(&user, f.store_id)?;
    load_product(&state, id, store).await.map(Json)
}

async fn load_product(state: &AppState, id: Uuid, store: Option<Uuid>) -> ApiResult<ProductDto> {
    let dto: Option<ProductDto> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_PRODUCT} WHERE p.id = $2"
    )))
    .bind(store)
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    dto.ok_or(ApiError::NotFound)
}

#[derive(Deserialize)]
pub struct ProductInput {
    pub category_id: Option<Uuid>,
    pub sku: Option<String>,
    pub barcode: Option<String>,
    pub name_en: Option<String>,
    pub name_rw: Option<String>,
    pub description: Option<String>,
    pub brand: Option<String>,
    pub unit: Option<String>,
    pub min_stock: Option<Decimal>,
    pub is_active: Option<bool>,
    /// Initial selling price; later changes go through /products/{id}/prices.
    pub price: Option<Decimal>,
}

fn check_min_stock(v: Option<Decimal>) -> ApiResult<Option<Decimal>> {
    match v {
        Some(m) if m < Decimal::ZERO => Err(ApiError::validation(
            "negative",
            "min_stock",
            "cannot be negative",
        )),
        other => Ok(other),
    }
}

fn check_price(price: Decimal) -> ApiResult<Decimal> {
    if price <= Decimal::ZERO || price.scale() > 2 {
        return Err(ApiError::validation(
            "invalid_price",
            "price",
            "price must be positive with at most 2 decimals",
        ));
    }
    Ok(price)
}

async fn create_product(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<ProductInput>,
) -> ApiResult<(StatusCode, Json<ProductDto>)> {
    user.require(&[Role::Admin])?;
    let category = req
        .category_id
        .ok_or_else(|| ApiError::validation("required", "category_id", "category is required"))?;
    let price = req.price.map(check_price).transpose()?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let active: Option<bool> = sqlx::query_scalar("SELECT is_active FROM categories WHERE id = $1")
        .bind(category)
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
        "INSERT INTO products (category_id, sku, barcode, name_en, name_rw, description, brand, unit, min_stock)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, coalesce($9, 0)) RETURNING id",
    )
    .bind(category)
    .bind(required(req.sku.as_deref().unwrap_or(""), "sku")?.to_uppercase())
    .bind(optional(req.barcode))
    .bind(required(req.name_en.as_deref().unwrap_or(""), "name_en")?)
    .bind(required(req.name_rw.as_deref().unwrap_or(""), "name_rw")?)
    .bind(optional(req.description))
    .bind(optional(req.brand))
    .bind(required(req.unit.as_deref().unwrap_or(""), "unit")?)
    .bind(check_min_stock(req.min_stock)?)
    .fetch_one(&mut *tx)
    .await?;
    if let Some(p) = price {
        sqlx::query("INSERT INTO product_prices (product_id, price, valid_from, set_by) VALUES ($1, $2, now(), $3)")
            .bind(id)
            .bind(p)
            .bind(user.id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(load_product(&state, id, None).await?),
    ))
}

async fn update_product(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<ProductInput>,
) -> ApiResult<Json<ProductDto>> {
    user.require(&[Role::Admin])?;
    if req.price.is_some() {
        return Err(ApiError::validation(
            "use_price_endpoint",
            "price",
            "change prices through the price history",
        ));
    }
    let sku = req
        .sku
        .as_deref()
        .map(|s| required(s, "sku").map(|s| s.to_uppercase()))
        .transpose()?;
    let name_en = req
        .name_en
        .as_deref()
        .map(|n| required(n, "name_en"))
        .transpose()?;
    let name_rw = req
        .name_rw
        .as_deref()
        .map(|n| required(n, "name_rw"))
        .transpose()?;
    let unit = req
        .unit
        .as_deref()
        .map(|u| required(u, "unit"))
        .transpose()?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let updated = sqlx::query(
        "UPDATE products SET category_id = coalesce($2, category_id), sku = coalesce($3, sku),
                barcode = coalesce($4, barcode), name_en = coalesce($5, name_en), name_rw = coalesce($6, name_rw),
                description = coalesce($7, description), brand = coalesce($8, brand), unit = coalesce($9, unit),
                min_stock = coalesce($10, min_stock), is_active = coalesce($11, is_active)
          WHERE id = $1",
    )
    .bind(id)
    .bind(req.category_id)
    .bind(sku)
    .bind(optional(req.barcode))
    .bind(name_en)
    .bind(name_rw)
    .bind(optional(req.description))
    .bind(optional(req.brand))
    .bind(unit)
    .bind(check_min_stock(req.min_stock)?)
    .bind(req.is_active)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    tx.commit().await?;
    Ok(Json(load_product(&state, id, None).await?))
}

// Prices -----------------------------------------------------------------------

#[derive(Serialize, sqlx::FromRow)]
pub struct PriceDto {
    pub id: Uuid,
    pub price: Decimal,
    pub valid_from: DateTime<Utc>,
    pub valid_to: Option<DateTime<Utc>>,
    pub set_by: Uuid,
}

async fn list_prices(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<PriceDto>>> {
    user.require(STAFF)?;
    let items = sqlx::query_as(
        "SELECT id, price, valid_from, valid_to, set_by FROM product_prices WHERE product_id = $1 ORDER BY valid_from DESC",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(items))
}

#[derive(Deserialize)]
pub struct SetPrice {
    pub price: Decimal,
    /// Defaults to now; may be in the future to schedule a change.
    pub valid_from: Option<DateTime<Utc>>,
}

/// Starts a new price period and closes the open one at the same instant.
async fn set_price(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<SetPrice>,
) -> ApiResult<(StatusCode, Json<PriceDto>)> {
    user.require(&[Role::Admin])?;
    let price = check_price(req.price)?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let now: DateTime<Utc> = sqlx::query_scalar("SELECT now()")
        .fetch_one(&mut *tx)
        .await?;
    let from = req.valid_from.unwrap_or(now);
    if from < now {
        return Err(ApiError::validation(
            "past_date",
            "valid_from",
            "prices cannot be back-dated",
        ));
    }
    // Locks the product so concurrent price changes serialize.
    let locked: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM products WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    if locked.is_none() {
        return Err(ApiError::NotFound);
    }
    let open: Option<(Uuid, DateTime<Utc>)> = sqlx::query_as(
        "SELECT id, valid_from FROM product_prices WHERE product_id = $1 AND valid_to IS NULL",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((open_id, open_from)) = open {
        if open_from >= from {
            return Err(ApiError::conflict(
                "price_overlap",
                "a price already starts at or after this date",
            ));
        }
        sqlx::query("UPDATE product_prices SET valid_to = $2 WHERE id = $1")
            .bind(open_id)
            .bind(from)
            .execute(&mut *tx)
            .await?;
    }
    let dto = sqlx::query_as(
        "INSERT INTO product_prices (product_id, price, valid_from, set_by) VALUES ($1, $2, $3, $4)
         RETURNING id, price, valid_from, valid_to, set_by",
    )
    .bind(id)
    .bind(price)
    .bind(from)
    .bind(user.id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(dto)))
}
