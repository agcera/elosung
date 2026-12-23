//! Suppliers and purchases. A purchase is entered and posted in one step: batches are
//! immutable, so there is no editable draft stage exposed to clients.

use std::collections::HashSet;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    AppState,
    auth::{AuthUser, Role},
    db,
    error::{ApiError, ApiResult},
    idempotency::{self, Begin},
    pagination::{Page, PageParams, like},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/suppliers", get(list_suppliers).post(create_supplier))
        .route("/suppliers/{id}", get(get_supplier).patch(update_supplier))
        .route("/purchases", get(list_purchases).post(create_purchase))
        .route("/purchases/{id}", get(get_purchase))
        .route("/purchases/{id}/reverse", post(reverse_purchase))
        .route("/purchases/{id}/labels", get(purchase_labels))
}

#[derive(Deserialize)]
pub struct LabelQuery {
    /// Labels per batch; defaults to 1.
    pub copies: Option<u32>,
}

pub const MAX_LABELS: u32 = 480;

/// Printable batch labels (with barcodes) for every batch of a purchase.
async fn purchase_labels(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Query(q): Query<LabelQuery>,
) -> ApiResult<impl axum::response::IntoResponse> {
    user.require(&[Role::Admin])?;
    let copies = q.copies.unwrap_or(1);
    let rows: Vec<(String, String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT pu.number, p.name_en, b.created_at
           FROM batches b JOIN products p ON p.id = b.product_id JOIN purchases pu ON pu.id = b.purchase_id
          WHERE b.purchase_id = $1 ORDER BY lower(p.name_en)",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    if rows.is_empty() {
        return Err(ApiError::NotFound);
    }
    if copies == 0 || copies.saturating_mul(rows.len() as u32) > MAX_LABELS {
        return Err(ApiError::validation(
            "invalid_copies",
            "copies",
            format!("1 to {MAX_LABELS} labels per sheet run"),
        ));
    }
    let labels: Vec<_> = rows
        .into_iter()
        .map(
            |(purchase_number, product_name, received)| crate::pdf::LabelInput {
                purchase_number,
                product_name,
                received,
                copies,
            },
        )
        .collect();
    let bytes = crate::pdf::batch_labels(&labels).await?;
    Ok((
        [
            (
                axum::http::header::CONTENT_TYPE,
                "application/pdf".to_string(),
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                "inline; filename=\"batch-labels.pdf\"".to_string(),
            ),
        ],
        bytes,
    ))
}

fn trimmed(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

// Suppliers --------------------------------------------------------------------

#[derive(Serialize, sqlx::FromRow)]
pub struct SupplierDto {
    pub id: Uuid,
    pub company_name: String,
    pub contact_person: String,
    pub phone: String,
    pub email: Option<String>,
    pub tin: Option<String>,
    pub location: Option<String>,
    pub is_active: bool,
}

const SUPPLIER_COLS: &str =
    "id, company_name, contact_person, phone, email, tin, location, is_active";

#[derive(Deserialize)]
pub struct SupplierQuery {
    pub q: Option<String>,
    pub include_inactive: Option<bool>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

async fn list_suppliers(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<SupplierQuery>,
) -> ApiResult<Json<Page<SupplierDto>>> {
    user.require(&[Role::Admin])?;
    let pg = PageParams {
        page: f.page,
        per_page: f.per_page,
    };
    let search = like(&f.q);
    let filter = "WHERE (is_active OR $1)
                    AND ($2::text IS NULL OR lower(company_name) LIKE $2 OR lower(contact_person) LIKE $2
                         OR phone LIKE $2 OR lower(coalesce(tin, '')) LIKE $2)";
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM suppliers {filter}"
    )))
    .bind(f.include_inactive.unwrap_or(false))
    .bind(&search)
    .fetch_one(&state.db)
    .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {SUPPLIER_COLS} FROM suppliers {filter} ORDER BY lower(company_name) LIMIT $3 OFFSET $4"
    )))
    .bind(f.include_inactive.unwrap_or(false))
    .bind(&search)
    .bind(pg.per_page())
    .bind(pg.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(pg.wrap(items, total)))
}

async fn get_supplier(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<SupplierDto>> {
    user.require(&[Role::Admin])?;
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {SUPPLIER_COLS} FROM suppliers WHERE id = $1"
    )))
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .map(Json)
    .ok_or(ApiError::NotFound)
}

#[derive(Deserialize)]
pub struct SupplierInput {
    pub company_name: Option<String>,
    pub contact_person: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub tin: Option<String>,
    pub location: Option<String>,
    pub is_active: Option<bool>,
}

fn need(v: &Option<String>, field: &'static str) -> ApiResult<String> {
    trimmed(v.clone())
        .ok_or_else(|| ApiError::validation("required", field, format!("{field} is required")))
}

async fn create_supplier(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<SupplierInput>,
) -> ApiResult<(StatusCode, Json<SupplierDto>)> {
    user.require(&[Role::Admin])?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let dto = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO suppliers (company_name, contact_person, phone, email, tin, location)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING {SUPPLIER_COLS}"
    )))
    .bind(need(&req.company_name, "company_name")?)
    .bind(need(&req.contact_person, "contact_person")?)
    .bind(need(&req.phone, "phone")?)
    .bind(trimmed(req.email).map(|e| e.to_lowercase()))
    .bind(trimmed(req.tin))
    .bind(trimmed(req.location))
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(dto)))
}

async fn update_supplier(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<SupplierInput>,
) -> ApiResult<Json<SupplierDto>> {
    user.require(&[Role::Admin])?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let dto: Option<SupplierDto> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE suppliers SET company_name = coalesce($2, company_name), contact_person = coalesce($3, contact_person),
                phone = coalesce($4, phone), email = coalesce($5, email), tin = coalesce($6, tin),
                location = coalesce($7, location), is_active = coalesce($8, is_active)
          WHERE id = $1 RETURNING {SUPPLIER_COLS}"
    )))
    .bind(id)
    .bind(trimmed(req.company_name))
    .bind(trimmed(req.contact_person))
    .bind(trimmed(req.phone))
    .bind(trimmed(req.email).map(|e| e.to_lowercase()))
    .bind(trimmed(req.tin))
    .bind(trimmed(req.location))
    .bind(req.is_active)
    .fetch_optional(&mut *tx)
    .await?;
    let dto = dto.ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    Ok(Json(dto))
}

// Purchases --------------------------------------------------------------------

#[derive(Serialize, sqlx::FromRow)]
pub struct PurchaseSummary {
    pub id: Uuid,
    pub number: Option<String>,
    pub supplier_id: Uuid,
    pub supplier_name: String,
    pub purchase_date: NaiveDate,
    pub store_id: Uuid,
    pub status: String,
    pub notes: Option<String>,
    pub total_cost: Decimal,
    pub posted_at: Option<DateTime<Utc>>,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct BatchDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub product_name_en: String,
    pub product_name_rw: String,
    pub qty_received: Decimal,
    pub unit_cost: Decimal,
    pub extra_unit_cost: Decimal,
    pub landed_unit_cost: Decimal,
}

#[derive(Serialize)]
pub struct PurchaseDto {
    #[serde(flatten)]
    pub summary: PurchaseSummary,
    pub items: Vec<BatchDto>,
    /// Why reversing would be refused right now: `stock_used` when some received stock
    /// has left the receiving store. `None` when it can be reversed or is not posted.
    pub reversal_block: Option<&'static str>,
}

const SELECT_PURCHASE: &str = "
    SELECT p.id, p.number, p.supplier_id, s.company_name AS supplier_name,
           p.purchase_date, p.store_id, p.status::text AS status, p.notes, p.posted_at,
           coalesce((SELECT sum(round(b.qty_received * b.landed_unit_cost, 2)) FROM batches b WHERE b.purchase_id = p.id), 0)
               ::numeric(20,2) AS total_cost
      FROM purchases p JOIN suppliers s ON s.id = p.supplier_id";

#[derive(Deserialize)]
pub struct PurchaseQuery {
    pub supplier_id: Option<Uuid>,
    pub status: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub q: Option<String>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

async fn list_purchases(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<PurchaseQuery>,
) -> ApiResult<Json<Page<PurchaseSummary>>> {
    user.require(&[Role::Admin])?;
    let pg = PageParams {
        page: f.page,
        per_page: f.per_page,
    };
    let search = like(&f.q);
    let filter = "WHERE ($1::uuid IS NULL OR p.supplier_id = $1)
                    AND ($2::text IS NULL OR p.status::text = $2)
                    AND ($3::date IS NULL OR p.purchase_date >= $3)
                    AND ($4::date IS NULL OR p.purchase_date <= $4)
                    AND ($5::text IS NULL OR lower(coalesce(p.number, '')) LIKE $5
                         OR lower(s.company_name) LIKE $5)";
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM purchases p JOIN suppliers s ON s.id = p.supplier_id {filter}"
    )))
    .bind(f.supplier_id)
    .bind(&f.status)
    .bind(f.from)
    .bind(f.to)
    .bind(&search)
    .fetch_one(&state.db)
    .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_PURCHASE} {filter} ORDER BY p.purchase_date DESC, p.created_at DESC LIMIT $6 OFFSET $7"
    )))
    .bind(f.supplier_id)
    .bind(&f.status)
    .bind(f.from)
    .bind(f.to)
    .bind(&search)
    .bind(pg.per_page())
    .bind(pg.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(pg.wrap(items, total)))
}

async fn load_purchase(conn: &mut sqlx::PgConnection, id: Uuid) -> ApiResult<PurchaseDto> {
    let summary: Option<PurchaseSummary> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_PURCHASE} WHERE p.id = $1"
    )))
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let summary = summary.ok_or(ApiError::NotFound)?;
    let items = sqlx::query_as(
        "SELECT b.id, b.product_id, pr.name_en AS product_name_en, pr.name_rw AS product_name_rw,
                b.qty_received, b.unit_cost, b.extra_unit_cost, b.landed_unit_cost
           FROM batches b JOIN products pr ON pr.id = b.product_id
          WHERE b.purchase_id = $1 ORDER BY lower(pr.name_en)",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let stock_used: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM purchases p JOIN batches b ON b.purchase_id = p.id
                          LEFT JOIN store_stock ss ON ss.batch_id = b.id AND ss.store_id = p.store_id
                         WHERE p.id = $1 AND p.status = 'POSTED'
                           AND coalesce(ss.quantity, 0) < b.qty_received)",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(PurchaseDto {
        summary,
        items,
        reversal_block: stock_used.then_some("stock_used"),
    })
}

async fn get_purchase(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<PurchaseDto>> {
    user.require(&[Role::Admin])?;
    Ok(Json(
        load_purchase(&mut *state.db.acquire().await?, id).await?,
    ))
}

#[derive(Deserialize, Serialize)]
pub struct PurchaseItemInput {
    pub product_id: Uuid,
    pub qty: Decimal,
    pub unit_cost: Decimal,
    /// Transport, customs and other costs per unit.
    pub extra_unit_cost: Option<Decimal>,
    /// New selling price for the product in every store, effective when the purchase is saved.
    pub selling_price: Option<Decimal>,
}

#[derive(Deserialize, Serialize)]
pub struct CreatePurchase {
    pub supplier_id: Uuid,
    /// Defaults to today in Kigali.
    pub purchase_date: Option<NaiveDate>,
    pub notes: Option<String>,
    pub items: Vec<PurchaseItemInput>,
}

fn check_qty(q: Decimal, field: &'static str) -> ApiResult<()> {
    if q <= Decimal::ZERO || q.scale() > 3 {
        return Err(ApiError::validation(
            "invalid_quantity",
            field,
            "quantity must be positive with at most 3 decimals",
        ));
    }
    Ok(())
}

/// Records a purchase, receives every line as a new batch into the main store and posts it,
/// all in one transaction. A product appears once per purchase, so purchase number and product
/// identify a batch.
/// Send an `Idempotency-Key` header so retries cannot receive the stock twice.
async fn create_purchase(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Json(req): Json<CreatePurchase>,
) -> ApiResult<Response> {
    user.require(&[Role::Admin])?;
    let key = idempotency::key(&headers)?;
    if req.items.is_empty() {
        return Err(ApiError::validation(
            "purchase_empty",
            "items",
            "add at least one item",
        ));
    }
    if req.items.len() > 99 {
        return Err(ApiError::validation(
            "too_many_items",
            "items",
            "at most 99 items per purchase",
        ));
    }
    let mut seen = HashSet::new();
    for item in &req.items {
        if !seen.insert(item.product_id) {
            return Err(ApiError::validation(
                "duplicate_product",
                "items",
                "each product may appear once",
            ));
        }
        check_qty(item.qty, "qty")?;
        if item.unit_cost < Decimal::ZERO || item.extra_unit_cost.is_some_and(|c| c < Decimal::ZERO)
        {
            return Err(ApiError::validation(
                "negative_cost",
                "unit_cost",
                "costs cannot be negative",
            ));
        }
    }

    let mut tx = db::begin(&state.db, &user.ctx).await?;
    if let Some(k) = &key
        && let Begin::Replay(status, body) =
            idempotency::begin(&mut tx, user.id, k, "POST /purchases", &req).await?
    {
        return Ok((status, Json(body)).into_response());
    }
    let supplier_ok: Option<bool> =
        sqlx::query_scalar("SELECT is_active FROM suppliers WHERE id = $1")
            .bind(req.supplier_id)
            .fetch_optional(&mut *tx)
            .await?;
    if supplier_ok != Some(true) {
        return Err(ApiError::validation(
            "supplier_not_found",
            "supplier_id",
            "supplier does not exist or is inactive",
        ));
    }
    let main: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM stores WHERE store_type = 'MAIN' AND is_active")
            .fetch_optional(&mut *tx)
            .await?;
    let main =
        main.ok_or_else(|| ApiError::conflict("no_main_store", "create the main store first"))?;

    let purchase: Uuid = sqlx::query_scalar(
        "INSERT INTO purchases (supplier_id, purchase_date, store_id, notes, created_by)
         VALUES ($1, coalesce($2, (now() AT TIME ZONE 'Africa/Kigali')::date), $3, $4, $5) RETURNING id",
    )
    .bind(req.supplier_id)
    .bind(req.purchase_date)
    .bind(main)
    .bind(trimmed(req.notes))
    .bind(user.id)
    .fetch_one(&mut *tx)
    .await?;
    let number: String = sqlx::query_scalar("SELECT next_document_number('PUR')")
        .fetch_one(&mut *tx)
        .await?;

    for item in &req.items {
        let product_ok: Option<bool> =
            sqlx::query_scalar("SELECT is_active FROM products WHERE id = $1")
                .bind(item.product_id)
                .fetch_optional(&mut *tx)
                .await?;
        if product_ok != Some(true) {
            return Err(ApiError::validation(
                "product_not_found",
                "product_id",
                "product does not exist or is inactive",
            ));
        }
        let batch: Uuid = sqlx::query_scalar(
            "INSERT INTO batches (purchase_id, product_id, qty_received, unit_cost, extra_unit_cost)
             VALUES ($1, $2, $3, $4, $5) RETURNING id",
        )
        .bind(purchase)
        .bind(item.product_id)
        .bind(item.qty)
        .bind(item.unit_cost)
        .bind(item.extra_unit_cost.unwrap_or(Decimal::ZERO))
        .fetch_one(&mut *tx)
        .await?;
        if let Some(price) = item.selling_price {
            let current: Option<Decimal> = sqlx::query_scalar(
                "SELECT price FROM product_prices WHERE product_id = $1 AND valid_to IS NULL AND valid_from <= now()",
            )
            .bind(item.product_id)
            .fetch_optional(&mut *tx)
            .await?;
            if current != Some(price) {
                let now: DateTime<Utc> = sqlx::query_scalar("SELECT now()")
                    .fetch_one(&mut *tx)
                    .await?;
                crate::catalog::open_price(&mut tx, item.product_id, price, now, user.id).await?;
            }
        }
        sqlx::query(
            "INSERT INTO stock_movements (store_id, batch_id, movement_type, qty_change, balance_after, ref_type, ref_id, actor_id)
             VALUES ($1, $2, 'RECEIPT', $3, 0, 'PURCHASE', $4, $5)",
        )
        .bind(main)
        .bind(batch)
        .bind(item.qty)
        .bind(purchase)
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query("UPDATE purchases SET status = 'POSTED', posted_by = $2, posted_at = now(), number = $3 WHERE id = $1")
        .bind(purchase)
        .bind(user.id)
        .bind(&number)
        .execute(&mut *tx)
        .await?;
    let dto = load_purchase(&mut tx, purchase).await?;
    let body = serde_json::to_value(&dto).map_err(anyhow::Error::from)?;
    if let Some(k) = &key {
        idempotency::finish(&mut tx, user.id, k, StatusCode::CREATED, &body).await?;
    }
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(body)).into_response())
}

#[derive(Deserialize)]
pub struct ReverseRequest {
    pub reason: String,
}

/// Cancels a posted purchase by removing every batch it received from the main store.
/// Fails with `insufficient_stock` once any of that stock has been transferred or sold.
async fn reverse_purchase(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<ReverseRequest>,
) -> ApiResult<Json<PurchaseDto>> {
    user.require(&[Role::Admin])?;
    let reason = trimmed(Some(req.reason))
        .ok_or_else(|| ApiError::validation("required", "reason", "a reason is required"))?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let row: Option<(String, Uuid)> =
        sqlx::query_as("SELECT status::text, store_id FROM purchases WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    let (status, store) = row.ok_or(ApiError::NotFound)?;
    if status != "POSTED" {
        return Err(ApiError::conflict(
            "not_posted",
            "only posted purchases can be reversed",
        ));
    }
    sqlx::query("UPDATE purchases SET status = 'REVERSED' WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let batches: Vec<(Uuid, Decimal)> =
        sqlx::query_as("SELECT id, qty_received FROM batches WHERE purchase_id = $1 ORDER BY id")
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
    for (batch, qty) in batches {
        sqlx::query(
            "INSERT INTO stock_movements (store_id, batch_id, movement_type, qty_change, balance_after, ref_type, ref_id, actor_id, reason)
             VALUES ($1, $2, 'RECEIPT_REVERSAL', $3, 0, 'PURCHASE', $4, $5, $6)",
        )
        .bind(store)
        .bind(batch)
        .bind(-qty)
        .bind(id)
        .bind(user.id)
        .bind(&reason)
        .execute(&mut *tx)
        .await?;
    }
    let dto = load_purchase(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}
