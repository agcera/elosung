//! Sales: drafts with batch allocation, discount requests, posting (invoice) and reversal.
//! Prices and totals are always computed here and checked again by the database.

use std::collections::HashMap;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{
    AppState, archive,
    auth::{AuthUser, Role},
    customers::{self, CustomerInput},
    db,
    debts::{self, InstallmentDto, InstallmentInput},
    error::{ApiError, ApiResult},
    idempotency::{self, Begin},
    pagination::{Page, PageParams, like},
    payments::{self, PaymentPart, Receipt},
    pdf,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/sales", get(list).post(create))
        .route("/sales/{id}", get(get_one).put(replace).delete(discard))
        .route("/sales/{id}/post", post(post_sale))
        .route("/sales/{id}/reverse", post(reverse))
        .route("/sales/{id}/pdf", get(invoice_pdf))
        .route("/sales/{id}/discount-requests", post(request_discount))
        .route("/discount-requests", get(list_discounts))
        .route("/discount-requests/{id}/approve", post(approve_discount))
        .route("/discount-requests/{id}/reject", post(reject_discount))
}

const SELLERS: &[Role] = &[Role::Admin, Role::StoreManager];

fn round2(v: Decimal) -> Decimal {
    v.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

// DTOs -------------------------------------------------------------------------

#[derive(Serialize, sqlx::FromRow)]
pub struct SaleSummary {
    pub id: Uuid,
    pub number: Option<String>,
    pub customer_id: Uuid,
    pub customer_name: String,
    pub company_name: Option<String>,
    pub store_id: Uuid,
    pub store_name: String,
    pub sold_by: Uuid,
    pub sold_by_name: String,
    pub status: String,
    pub revision: i32,
    pub subtotal: Decimal,
    pub discount_percent: Decimal,
    pub discount_amount: Decimal,
    pub total: Decimal,
    pub notes: Option<String>,
    pub posted_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    /// Posted invoices only.
    pub paid: Option<Decimal>,
    pub balance: Option<Decimal>,
    pub payment_state: Option<String>,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct SaleBatch {
    #[serde(skip)]
    pub sale_item_id: Uuid,
    pub batch_id: Uuid,
    pub purchase_number: String,
    pub qty: Decimal,
    /// Admin only.
    #[sqlx(skip)]
    pub unit_cost: Option<Decimal>,
    #[serde(skip)]
    pub unit_cost_snapshot: Decimal,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct SaleLine {
    pub id: Uuid,
    pub product_id: Uuid,
    pub product_name_en: String,
    pub product_name_rw: String,
    pub unit: String,
    pub qty: Decimal,
    pub price_id: Uuid,
    pub unit_price: Decimal,
    pub discount_amount: Decimal,
    pub line_total: Decimal,
    /// Drafts: the price now in force differs from the line's price; refresh the draft.
    pub price_outdated: bool,
    pub proforma_item_id: Option<Uuid>,
    pub proforma_number: Option<String>,
    /// The price quoted on the proforma, when it differs from the sale price.
    pub quoted_unit_price: Option<Decimal>,
    #[sqlx(skip)]
    pub batches: Vec<SaleBatch>,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct DiscountDto {
    pub id: Uuid,
    pub sale_id: Uuid,
    pub sale_revision: i32,
    pub percent: Decimal,
    pub reason: String,
    pub status: String,
    pub requested_by: Uuid,
    pub requested_by_name: String,
    pub requested_at: DateTime<Utc>,
    pub decided_by: Option<Uuid>,
    pub decided_at: Option<DateTime<Utc>>,
}

#[derive(Serialize)]
pub struct SaleDto {
    #[serde(flatten)]
    pub summary: SaleSummary,
    pub items: Vec<SaleLine>,
    pub discount_requests: Vec<DiscountDto>,
    /// The invoice total; for a draft, what it will be with the approved discount.
    pub payable: Decimal,
    /// When the unpaid part is due; empty for drafts and invoices paid at once.
    pub installments: Vec<InstallmentDto>,
    pub reversal_reason: Option<String>,
}

const SELECT_SALE: &str = "
    SELECT s.id, s.number, s.customer_id, c.full_name AS customer_name, c.company_name, s.store_id,
           st.name AS store_name, s.sold_by, u.full_name AS sold_by_name, s.status::text AS status, s.revision,
           s.subtotal, s.discount_percent, s.discount_amount, s.total, s.notes, s.posted_at, s.created_at,
           ib.paid, ib.balance, ib.payment_state
      FROM sales s
      JOIN customers c ON c.id = s.customer_id
      JOIN stores st ON st.id = s.store_id
      JOIN users u ON u.id = s.sold_by
      LEFT JOIN invoice_balances ib ON ib.sale_id = s.id";

const SELECT_DISCOUNT: &str = "
    SELECT d.id, d.sale_id, d.sale_revision, d.percent, d.reason, d.status::text AS status, d.requested_by,
           u.full_name AS requested_by_name, d.requested_at, d.decided_by, d.decided_at
      FROM discount_requests d JOIN users u ON u.id = d.requested_by";

fn discount_on(subtotal: Decimal, percent: Decimal) -> Decimal {
    round2(subtotal * percent / Decimal::from(100))
}

pub async fn load(conn: &mut PgConnection, id: Uuid, with_costs: bool) -> ApiResult<SaleDto> {
    let summary: Option<SaleSummary> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_SALE} WHERE s.id = $1"
    )))
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let summary = summary.ok_or(ApiError::NotFound)?;
    let mut items: Vec<SaleLine> = sqlx::query_as(
        "SELECT si.id, si.product_id, p.name_en AS product_name_en, p.name_rw AS product_name_rw, p.unit,
                si.qty, si.price_id, si.unit_price, si.discount_amount, si.line_total,
                (s.status = 'DRAFT' AND NOT EXISTS (
                    SELECT 1 FROM product_prices pp WHERE pp.id = si.price_id
                       AND pp.valid_from <= now() AND (pp.valid_to IS NULL OR pp.valid_to > now()))) AS price_outdated,
                si.proforma_item_id, pf.number AS proforma_number,
                CASE WHEN pi.unit_price <> si.unit_price THEN pi.unit_price END AS quoted_unit_price
           FROM sale_items si
           JOIN sales s ON s.id = si.sale_id
           JOIN products p ON p.id = si.product_id
           LEFT JOIN proforma_items pi ON pi.id = si.proforma_item_id
           LEFT JOIN proformas pf ON pf.id = pi.proforma_id
          WHERE si.sale_id = $1
          ORDER BY lower(p.name_en), si.id",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let batches: Vec<SaleBatch> = sqlx::query_as(
        "SELECT sb.sale_item_id, sb.batch_id, pu.number AS purchase_number, sb.qty, sb.unit_cost_snapshot
           FROM sale_item_batches sb JOIN sale_items si ON si.id = sb.sale_item_id JOIN batches b ON b.id = sb.batch_id
           JOIN purchases pu ON pu.id = b.purchase_id
          WHERE si.sale_id = $1 ORDER BY b.created_at, b.id",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    for mut b in batches {
        if with_costs {
            b.unit_cost = Some(b.unit_cost_snapshot);
        }
        if let Some(line) = items.iter_mut().find(|l| l.id == b.sale_item_id) {
            line.batches.push(b);
        }
    }
    let discount_requests: Vec<DiscountDto> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_DISCOUNT} WHERE d.sale_id = $1 ORDER BY d.requested_at DESC"
    )))
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let reversal_reason =
        sqlx::query_scalar("SELECT reason FROM sale_reversals WHERE sale_id = $1")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    let installments = debts::of_sale(conn, id).await?;
    let approved = discount_requests.iter().find(|d| {
        summary.status == "DRAFT" && d.status == "APPROVED" && d.sale_revision == summary.revision
    });
    let payable = summary.total
        - approved.map_or(Decimal::ZERO, |d| discount_on(summary.subtotal, d.percent));
    Ok(SaleDto {
        payable,
        summary,
        items,
        discount_requests,
        installments,
        reversal_reason,
    })
}

/// Who may open a sale: admins all; managers their store's sales and any store's posted
/// invoices (customer screens); customers their own posted invoices.
async fn load_visible(conn: &mut PgConnection, user: &AuthUser, id: Uuid) -> ApiResult<SaleDto> {
    let dto = load(conn, id, user.is_admin()).await?;
    let s = &dto.summary;
    let visible = match user.role {
        Role::Admin => true,
        Role::StoreManager => user.store_id == Some(s.store_id) || s.status != "DRAFT",
        Role::Customer => {
            s.status != "DRAFT" && {
                let own: Option<Uuid> =
                    sqlx::query_scalar("SELECT id FROM customers WHERE user_id = $1")
                        .bind(user.id)
                        .fetch_optional(&mut *conn)
                        .await?;
                own == Some(s.customer_id)
            }
        }
        Role::Marketer => false,
    };
    if visible {
        Ok(dto)
    } else {
        Err(ApiError::NotFound)
    }
}

/// Locks a draft the caller may change (admin, or a manager of its store).
async fn lock_draft(conn: &mut PgConnection, user: &AuthUser, id: Uuid) -> ApiResult<(Uuid, i32)> {
    user.require(SELLERS)?;
    let row: Option<(Uuid, String, i32)> = sqlx::query_as(
        "SELECT store_id, status::text, revision FROM sales WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let (store, status, revision) = row.ok_or(ApiError::NotFound)?;
    if !user.is_admin() && user.store_id != Some(store) {
        return Err(ApiError::NotFound);
    }
    if status != "DRAFT" {
        return Err(ApiError::conflict(
            "not_draft",
            "only draft sales can be changed",
        ));
    }
    Ok((store, revision))
}

// Draft input ------------------------------------------------------------------

#[derive(Deserialize, Serialize, Clone)]
pub struct LineInput {
    pub product_id: Uuid,
    pub qty: Decimal,
    /// Converts (part of) this proforma line.
    pub proforma_item_id: Option<Uuid>,
}

#[derive(Deserialize)]
pub struct SaleInput {
    pub customer_id: Option<Uuid>,
    pub new_customer: Option<CustomerInput>,
    /// Required for admins; managers always sell from their own store.
    pub store_id: Option<Uuid>,
    pub notes: Option<String>,
    pub items: Vec<LineInput>,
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

fn sale_store(user: &AuthUser, requested: Option<Uuid>) -> ApiResult<Uuid> {
    match user.role {
        Role::Admin => requested.ok_or_else(|| {
            ApiError::validation("required", "store_id", "choose the selling store")
        }),
        Role::StoreManager => {
            let own = user.store_id.ok_or(ApiError::Forbidden)?;
            if requested.is_some_and(|r| r != own) {
                return Err(ApiError::Forbidden);
            }
            Ok(own)
        }
        _ => Err(ApiError::Forbidden),
    }
}

async fn resolve_customer(
    conn: &mut PgConnection,
    user: &AuthUser,
    req: &SaleInput,
) -> ApiResult<Uuid> {
    match (req.customer_id, &req.new_customer) {
        (Some(id), None) => {
            let active: Option<bool> =
                sqlx::query_scalar("SELECT is_active FROM customers WHERE id = $1")
                    .bind(id)
                    .fetch_optional(&mut *conn)
                    .await?;
            if active != Some(true) {
                return Err(ApiError::validation(
                    "customer_not_found",
                    "customer_id",
                    "customer does not exist or is inactive",
                ));
            }
            Ok(id)
        }
        (None, Some(new)) => customers::insert(conn, new, user.id).await,
        _ => Err(ApiError::validation(
            "customer_required",
            "customer_id",
            "choose a customer or register a new one",
        )),
    }
}

/// Assigns a sale line to the store's oldest batches of the product. `used` holds what earlier
/// lines of the same sale already took from each batch.
async fn take_oldest(
    conn: &mut PgConnection,
    store: Uuid,
    item: Uuid,
    product: Uuid,
    qty: Decimal,
    used: &mut HashMap<Uuid, Decimal>,
) -> ApiResult<()> {
    let stock: Vec<(Uuid, Decimal, Decimal)> = sqlx::query_as(
        "SELECT ss.batch_id, ss.quantity, b.landed_unit_cost FROM store_stock ss JOIN batches b ON b.id = ss.batch_id
          WHERE ss.store_id = $1 AND b.product_id = $2 AND ss.quantity > 0
          ORDER BY b.created_at, b.id",
    )
    .bind(store)
    .bind(product)
    .fetch_all(&mut *conn)
    .await?;
    let mut left = qty;
    for (batch, in_stock, cost) in stock {
        if left.is_zero() {
            break;
        }
        let taken = used.entry(batch).or_default();
        let take = left.min(in_stock - *taken);
        if take <= Decimal::ZERO {
            continue;
        }
        *taken += take;
        left -= take;
        sqlx::query(
            "INSERT INTO sale_item_batches (sale_item_id, batch_id, qty, unit_cost_snapshot, net_revenue)
             VALUES ($1, $2, $3, $4, 0)",
        )
        .bind(item)
        .bind(batch)
        .bind(take)
        .bind(cost)
        .execute(&mut *conn)
        .await?;
    }
    if left > Decimal::ZERO {
        return Err(ApiError::conflict(
            "insufficient_stock",
            "not enough stock in this store",
        ));
    }
    Ok(())
}

/// Inserts lines with their batch allocations and refreshes the draft totals.
async fn write_items(
    conn: &mut PgConnection,
    sale: Uuid,
    store: Uuid,
    items: &[LineInput],
) -> ApiResult<()> {
    if items.is_empty() {
        return Err(ApiError::validation(
            "sale_empty",
            "items",
            "add at least one product",
        ));
    }
    if items.len() > 200 {
        return Err(ApiError::validation(
            "too_many_items",
            "items",
            "at most 200 lines per sale",
        ));
    }
    // Stock already promised to earlier lines of this draft, per batch.
    let mut used: HashMap<Uuid, Decimal> = HashMap::new();
    let mut subtotal = Decimal::ZERO;

    for line in items {
        check_qty(line.qty, "qty")?;
        let price: Option<(bool, Option<Uuid>, Option<Decimal>)> = sqlx::query_as(
            "SELECT p.is_active, cp.id, cp.price FROM products p
               LEFT JOIN LATERAL (
                   SELECT id, price FROM product_prices
                    WHERE product_id = p.id AND valid_from <= now() AND (valid_to IS NULL OR valid_to > now())
               ) cp ON true
              WHERE p.id = $1",
        )
        .bind(line.product_id)
        .fetch_optional(&mut *conn)
        .await?;
        let (price_id, unit_price) = match price {
            Some((true, Some(id), Some(p))) => (id, p),
            Some((true, _, _)) => {
                return Err(ApiError::conflict(
                    "no_price",
                    "a product on the sale has no current price",
                ));
            }
            _ => {
                return Err(ApiError::validation(
                    "product_not_found",
                    "product_id",
                    "product does not exist or is inactive",
                ));
            }
        };

        let gross = round2(line.qty * unit_price);
        subtotal += gross;
        let item: Uuid = sqlx::query_scalar(
            "INSERT INTO sale_items (sale_id, product_id, price_id, proforma_item_id, qty, unit_price, line_total)
             VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
        )
        .bind(sale)
        .bind(line.product_id)
        .bind(price_id)
        .bind(line.proforma_item_id)
        .bind(line.qty)
        .bind(unit_price)
        .bind(gross)
        .fetch_one(&mut *conn)
        .await?;
        take_oldest(conn, store, item, line.product_id, line.qty, &mut used).await?;
    }
    sqlx::query(
        "UPDATE sales SET subtotal = $2, discount_percent = 0, discount_amount = 0, total = $2 WHERE id = $1",
    )
    .bind(sale)
    .bind(subtotal)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

fn clean_notes(n: &Option<String>) -> Option<String> {
    n.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<SaleInput>,
) -> ApiResult<(StatusCode, Json<SaleDto>)> {
    user.require(SELLERS)?;
    let store = sale_store(&user, req.store_id)?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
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
    let customer = resolve_customer(&mut tx, &user, &req).await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO sales (customer_id, store_id, sold_by, notes) VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(customer)
    .bind(store)
    .bind(user.id)
    .bind(clean_notes(&req.notes))
    .fetch_one(&mut *tx)
    .await?;
    write_items(&mut tx, id, store, &req.items).await?;
    let dto = load(&mut tx, id, user.is_admin()).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(dto)))
}

/// Replaces a draft's customer, notes and lines. Any change bumps the revision, which
/// invalidates pending or approved discounts.
async fn replace(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<SaleInput>,
) -> ApiResult<Json<SaleDto>> {
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let (store, _) = lock_draft(&mut tx, &user, id).await?;
    if req.store_id.is_some_and(|s| s != store) {
        return Err(ApiError::validation(
            "store_fixed",
            "store_id",
            "create a new sale to sell from another store",
        ));
    }
    let customer = resolve_customer(&mut tx, &user, &req).await?;
    sqlx::query(
        "DELETE FROM sale_item_batches WHERE sale_item_id IN (SELECT id FROM sale_items WHERE sale_id = $1)",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM sale_items WHERE sale_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE sales SET customer_id = $2, notes = $3 WHERE id = $1")
        .bind(id)
        .bind(customer)
        .bind(clean_notes(&req.notes))
        .execute(&mut *tx)
        .await?;
    write_items(&mut tx, id, store, &req.items).await?;
    let dto = load(&mut tx, id, user.is_admin()).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

/// Deletes a draft that has no discount history.
async fn discard(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    lock_draft(&mut tx, &user, id).await?;
    let has_requests: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM discount_requests WHERE sale_id = $1)")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    if has_requests {
        return Err(ApiError::conflict(
            "has_discount_requests",
            "drafts with discount requests are kept for the record",
        ));
    }
    sqlx::query(
        "DELETE FROM sale_item_batches WHERE sale_item_id IN (SELECT id FROM sale_items WHERE sale_id = $1)",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM sale_items WHERE sale_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM sales WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_one(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<SaleDto>> {
    Ok(Json(
        load_visible(&mut *state.db.acquire().await?, &user, id).await?,
    ))
}

#[derive(Deserialize)]
pub struct ListQuery {
    pub status: Option<String>,
    pub customer_id: Option<Uuid>,
    pub store_id: Option<Uuid>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    /// Invoice number, customer name, company or phone.
    pub q: Option<String>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

/// Admins see all sales. Managers see their store, or one customer's posted invoices
/// across every store when `customer_id` is given.
async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<ListQuery>,
) -> ApiResult<Json<Page<SaleSummary>>> {
    user.require(SELLERS)?;
    let (store, posted_only) = match (user.role, f.customer_id) {
        (Role::Admin, _) => (f.store_id, false),
        (_, Some(_)) if f.store_id.is_none() => (None, true),
        _ => (user.store_filter(f.store_id)?, false),
    };
    let pg = PageParams {
        page: f.page,
        per_page: f.per_page,
    };
    let search = like(&f.q);
    let filter = "WHERE ($1::uuid IS NULL OR s.store_id = $1)
                    AND ($2::uuid IS NULL OR s.customer_id = $2)
                    AND ($3::text IS NULL OR s.status::text = $3)
                    AND (NOT $4 OR s.status <> 'DRAFT')
                    AND ($5::date IS NULL OR (coalesce(s.posted_at, s.created_at) AT TIME ZONE 'Africa/Kigali')::date >= $5)
                    AND ($6::date IS NULL OR (coalesce(s.posted_at, s.created_at) AT TIME ZONE 'Africa/Kigali')::date <= $6)
                    AND ($7::text IS NULL OR lower(coalesce(s.number, '')) LIKE $7 OR lower(c.full_name) LIKE $7
                         OR lower(coalesce(c.company_name, '')) LIKE $7 OR c.phone LIKE $7)";
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM sales s JOIN customers c ON c.id = s.customer_id {filter}"
    )))
    .bind(store)
    .bind(f.customer_id)
    .bind(&f.status)
    .bind(posted_only)
    .bind(f.from)
    .bind(f.to)
    .bind(&search)
    .fetch_one(&state.db)
    .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_SALE} {filter} ORDER BY coalesce(s.posted_at, s.created_at) DESC LIMIT $8 OFFSET $9"
    )))
    .bind(store)
    .bind(f.customer_id)
    .bind(&f.status)
    .bind(posted_only)
    .bind(f.from)
    .bind(f.to)
    .bind(&search)
    .bind(pg.per_page())
    .bind(pg.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(pg.wrap(items, total)))
}

// Discounts --------------------------------------------------------------------

#[derive(Deserialize)]
pub struct DiscountInput {
    pub percent: Decimal,
    pub reason: String,
}

/// Managers request a discount on their draft; an admin's request is approved at once.
async fn request_discount(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<DiscountInput>,
) -> ApiResult<(StatusCode, Json<DiscountDto>)> {
    if req.percent <= Decimal::ZERO || req.percent > Decimal::from(100) || req.percent.scale() > 2 {
        return Err(ApiError::validation(
            "invalid_percent",
            "percent",
            "a percentage above 0 and up to 100",
        ));
    }
    let reason = req.reason.trim().to_string();
    if reason.is_empty() {
        return Err(ApiError::validation(
            "required",
            "reason",
            "a reason is required",
        ));
    }
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let (_, revision) = lock_draft(&mut tx, &user, id).await?;
    let open: Option<String> = sqlx::query_scalar(
        "SELECT status::text FROM discount_requests WHERE sale_id = $1 AND status IN ('PENDING', 'APPROVED')",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(status) = open {
        return Err(ApiError::conflict(
            if status == "PENDING" {
                "discount_pending"
            } else {
                "discount_already_approved"
            },
            "this draft already has an open discount; change the draft to start over",
        ));
    }
    let (status, decided_by) = if user.is_admin() {
        ("APPROVED", Some(user.id))
    } else {
        ("PENDING", None)
    };
    let did: Uuid = sqlx::query_scalar(
        "INSERT INTO discount_requests (sale_id, sale_revision, percent, reason, status, requested_by, decided_by, decided_at)
         VALUES ($1, $2, $3, $4, $5::discount_status, $6, $7, CASE WHEN $7::uuid IS NULL THEN NULL ELSE now() END)
         RETURNING id",
    )
    .bind(id)
    .bind(revision)
    .bind(req.percent)
    .bind(reason)
    .bind(status)
    .bind(user.id)
    .bind(decided_by)
    .fetch_one(&mut *tx)
    .await?;
    let dto = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_DISCOUNT} WHERE d.id = $1"
    )))
    .bind(did)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(dto)))
}

#[derive(Deserialize)]
pub struct DiscountQuery {
    pub status: Option<String>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

/// Admins see every request; managers see their store's.
async fn list_discounts(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<DiscountQuery>,
) -> ApiResult<Json<Page<DiscountDto>>> {
    user.require(SELLERS)?;
    let store = user.store_filter(None)?;
    let pg = PageParams {
        page: f.page,
        per_page: f.per_page,
    };
    let filter = "JOIN sales s ON s.id = d.sale_id
                  WHERE ($1::uuid IS NULL OR s.store_id = $1) AND ($2::text IS NULL OR d.status::text = $2)";
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM discount_requests d {filter}"
    )))
    .bind(store)
    .bind(&f.status)
    .fetch_one(&state.db)
    .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_DISCOUNT} {filter} ORDER BY d.requested_at DESC LIMIT $3 OFFSET $4"
    )))
    .bind(store)
    .bind(&f.status)
    .bind(pg.per_page())
    .bind(pg.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(pg.wrap(items, total)))
}

async fn decide(
    state: &AppState,
    user: &AuthUser,
    id: Uuid,
    approve: bool,
) -> ApiResult<Json<DiscountDto>> {
    user.require(&[Role::Admin])?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let row: Option<(String, i32, i32)> = sqlx::query_as(
        "SELECT d.status::text, d.sale_revision, s.revision FROM discount_requests d JOIN sales s ON s.id = d.sale_id
          WHERE d.id = $1 FOR UPDATE OF d",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let (status, req_rev, sale_rev) = row.ok_or(ApiError::NotFound)?;
    if status != "PENDING" {
        return Err(ApiError::conflict(
            "discount_state",
            "only pending requests can be decided",
        ));
    }
    if approve && req_rev != sale_rev {
        return Err(ApiError::conflict(
            "discount_revision",
            "the sale changed since the request",
        ));
    }
    sqlx::query(
        "UPDATE discount_requests SET status = $2::discount_status, decided_by = $3, decided_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(if approve { "APPROVED" } else { "REJECTED" })
    .bind(user.id)
    .execute(&mut *tx)
    .await?;
    let dto = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_DISCOUNT} WHERE d.id = $1"
    )))
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(dto))
}

async fn approve_discount(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<DiscountDto>> {
    decide(&state, &user, id, true).await
}

async fn reject_discount(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<DiscountDto>> {
    decide(&state, &user, id, false).await
}

// Posting ----------------------------------------------------------------------

#[derive(Deserialize, Serialize)]
pub struct PostInput {
    /// Required when a converted proforma line was quoted at a different price.
    #[serde(default)]
    pub accept_quote_price_changes: bool,
    /// What the customer pays now, one part per method. Empty when nothing is paid yet.
    #[serde(default)]
    pub payments: Vec<PaymentPart>,
    /// When the rest will be paid; required unless the invoice is paid in full.
    #[serde(default)]
    pub installments: Vec<InstallmentInput>,
}

/// Splits `total` over `weights` proportionally; rounding remainders go to the last share.
fn split(total: Decimal, weights: &[Decimal]) -> Vec<Decimal> {
    let sum: Decimal = weights.iter().copied().sum();
    if sum.is_zero() {
        return weights.iter().map(|_| Decimal::ZERO).collect();
    }
    let mut out: Vec<Decimal> = weights.iter().map(|w| round2(total * *w / sum)).collect();
    let diff = total - out.iter().copied().sum::<Decimal>();
    if let Some(last) = out.last_mut() {
        *last += diff;
    }
    out
}

fn respond(status: StatusCode, body: serde_json::Value) -> Response {
    (status, Json(body)).into_response()
}

/// Posts a draft as an invoice: applies the approved discount, deducts stock from the oldest
/// batches, assigns the INV number, records what is paid now and dates the rest, all in one
/// transaction.
/// Send an `Idempotency-Key` header so retries cannot post twice.
async fn post_sale(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(req): Json<PostInput>,
) -> ApiResult<Response> {
    user.require(SELLERS)?;
    let key = idempotency::key(&headers)?;
    let endpoint = format!("POST /sales/{id}/post");
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    if let Some(k) = &key
        && let Begin::Replay(status, body) =
            idempotency::begin(&mut tx, user.id, k, &endpoint, &req).await?
    {
        return Ok(respond(status, body));
    }

    let (store, revision) = lock_draft(&mut tx, &user, id).await?;
    let paid = payments::check_parts(&req.payments)?;
    let pending: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM discount_requests WHERE sale_id = $1 AND status = 'PENDING')",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if pending {
        return Err(ApiError::conflict(
            "discount_pending",
            "a discount request is awaiting the admin's decision",
        ));
    }
    let outdated: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sale_items si WHERE si.sale_id = $1 AND NOT EXISTS (
             SELECT 1 FROM product_prices pp WHERE pp.id = si.price_id
                AND pp.valid_from <= now() AND (pp.valid_to IS NULL OR pp.valid_to > now())))",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if outdated {
        return Err(ApiError::conflict(
            "price_changed",
            "a price changed since the draft was made; refresh the draft",
        ));
    }
    let quote_changed: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sale_items si JOIN proforma_items pi ON pi.id = si.proforma_item_id
                         WHERE si.sale_id = $1 AND pi.unit_price <> si.unit_price)",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if quote_changed && !req.accept_quote_price_changes {
        return Err(ApiError::conflict(
            "quote_price_changed",
            "the current price differs from the quoted price; confirm to continue",
        ));
    }

    let percent: Decimal = sqlx::query_scalar(
        "SELECT percent FROM discount_requests WHERE sale_id = $1 AND status = 'APPROVED' AND sale_revision = $2",
    )
    .bind(id)
    .bind(revision)
    .fetch_optional(&mut *tx)
    .await?
    .unwrap_or_default();

    let lines: Vec<(Uuid, Uuid, Decimal, Decimal)> = sqlx::query_as(
        "SELECT id, product_id, qty, unit_price FROM sale_items WHERE sale_id = $1 ORDER BY id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    // Other sales may have emptied the batches the draft was assigned to.
    sqlx::query(
        "DELETE FROM sale_item_batches WHERE sale_item_id IN (SELECT id FROM sale_items WHERE sale_id = $1)",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let mut used = HashMap::new();
    for (item, product, qty, _) in &lines {
        take_oldest(&mut tx, store, *item, *product, *qty, &mut used).await?;
    }
    let gross: Vec<Decimal> = lines.iter().map(|(_, _, q, p)| round2(*q * *p)).collect();
    let subtotal: Decimal = gross.iter().copied().sum();
    let discount = discount_on(subtotal, percent);
    let line_discounts = split(discount, &gross);

    for (((item, ..), g), d) in lines.iter().zip(&gross).zip(&line_discounts) {
        let net = *g - *d;
        sqlx::query("UPDATE sale_items SET discount_amount = $2, line_total = $3 WHERE id = $1")
            .bind(item)
            .bind(d)
            .bind(net)
            .execute(&mut *tx)
            .await?;
        let allocs: Vec<(Uuid, Decimal)> = sqlx::query_as(
            "SELECT id, qty FROM sale_item_batches WHERE sale_item_id = $1 ORDER BY id",
        )
        .bind(item)
        .fetch_all(&mut *tx)
        .await?;
        let weights: Vec<Decimal> = allocs.iter().map(|(_, q)| *q).collect();
        for ((alloc, _), revenue) in allocs.iter().zip(split(net, &weights)) {
            sqlx::query("UPDATE sale_item_batches SET net_revenue = $2 WHERE id = $1")
                .bind(alloc)
                .bind(revenue)
                .execute(&mut *tx)
                .await?;
        }
    }

    let per_batch: Vec<(Uuid, Decimal)> = sqlx::query_as(
        "SELECT sb.batch_id, sum(sb.qty) FROM sale_item_batches sb JOIN sale_items si ON si.id = sb.sale_item_id
          WHERE si.sale_id = $1 GROUP BY sb.batch_id ORDER BY sb.batch_id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    for (batch, qty) in per_batch {
        sqlx::query(
            "INSERT INTO stock_movements (store_id, batch_id, movement_type, qty_change, balance_after, ref_type, ref_id, actor_id)
             VALUES ($1, $2, 'SALE', $3, 0, 'SALE', $4, $5)",
        )
        .bind(store)
        .bind(batch)
        .bind(-qty)
        .bind(id)
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(
        "UPDATE sales SET status = 'POSTED', number = next_document_number('INV'), posted_at = now(),
                          subtotal = $2, discount_percent = $3, discount_amount = $4, total = $5
          WHERE id = $1",
    )
    .bind(id)
    .bind(subtotal)
    .bind(percent)
    .bind(discount)
    .bind(subtotal - discount)
    .execute(&mut *tx)
    .await?;

    let total = subtotal - discount;
    if paid > total {
        return Err(ApiError::conflict(
            "overpayment",
            format!("the invoice total is {total}; record at most that amount"),
        ));
    }
    if !req.payments.is_empty() {
        let customer: Uuid = sqlx::query_scalar("SELECT customer_id FROM sales WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        let receipt = Receipt {
            customer,
            store,
            paid_at: Utc::now(),
            notes: None,
            recorded_by: user.id,
        };
        payments::record(&mut tx, &receipt, &req.payments, &[(id, paid)]).await?;
    }
    debts::schedule(&mut tx, user.id, &[(id, total - paid)], &req.installments).await?;

    let dto = load(&mut tx, id, user.is_admin()).await?;
    let body = serde_json::to_value(&dto).map_err(anyhow::Error::from)?;
    if let Some(k) = &key {
        idempotency::finish(&mut tx, user.id, k, StatusCode::OK, &body).await?;
    }
    tx.commit().await?;
    archive_posted(state.clone(), user.ctx.clone(), id);
    Ok(respond(StatusCode::OK, body))
}

#[derive(Deserialize)]
pub struct ReverseInput {
    pub reason: String,
}

/// Admin-only full reversal: the goods return to the selling store's batches. Payments on
/// the invoice must be reversed first.
async fn reverse(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<ReverseInput>,
) -> ApiResult<Json<SaleDto>> {
    user.require(&[Role::Admin])?;
    let reason = req.reason.trim().to_string();
    if reason.is_empty() {
        return Err(ApiError::validation(
            "required",
            "reason",
            "a reason is required",
        ));
    }
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let row: Option<(String, Uuid)> =
        sqlx::query_as("SELECT status::text, store_id FROM sales WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    let (status, store) = row.ok_or(ApiError::NotFound)?;
    if status != "POSTED" {
        return Err(ApiError::conflict(
            "not_posted",
            "only posted invoices can be reversed",
        ));
    }
    sqlx::query("INSERT INTO sale_reversals (sale_id, reason, reversed_by) VALUES ($1, $2, $3)")
        .bind(id)
        .bind(&reason)
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE sales SET status = 'REVERSED' WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let per_batch: Vec<(Uuid, Decimal)> = sqlx::query_as(
        "SELECT sb.batch_id, sum(sb.qty) FROM sale_item_batches sb JOIN sale_items si ON si.id = sb.sale_item_id
          WHERE si.sale_id = $1 GROUP BY sb.batch_id ORDER BY sb.batch_id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    for (batch, qty) in per_batch {
        sqlx::query(
            "INSERT INTO stock_movements (store_id, batch_id, movement_type, qty_change, balance_after, ref_type, ref_id, actor_id, reason)
             VALUES ($1, $2, 'SALE_REVERSAL', $3, 0, 'SALE', $4, $5, $6)",
        )
        .bind(store)
        .bind(batch)
        .bind(qty)
        .bind(id)
        .bind(user.id)
        .bind(&reason)
        .execute(&mut *tx)
        .await?;
    }
    let dto = load(&mut tx, id, true).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

#[derive(Deserialize)]
pub struct PdfQuery {
    pub lang: Option<String>,
}

async fn invoice_pdf(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Query(q): Query<PdfQuery>,
) -> ApiResult<Response> {
    let mut conn = state.db.acquire().await?;
    let dto = load_visible(&mut conn, &user, id).await?;
    if dto.summary.status == "DRAFT" {
        return Err(ApiError::conflict("not_posted", "drafts have no invoice"));
    }
    let lang = match q.lang.as_deref() {
        Some(l @ ("en" | "rw")) => l.to_string(),
        Some(_) => {
            return Err(ApiError::validation(
                "invalid_language",
                "lang",
                "language must be en or rw",
            ));
        }
        None => invoice_language(&mut conn, dto.summary.customer_id).await?,
    };
    // The issued copy is archived without cost columns, whoever downloads it first.
    let issued = load(&mut conn, id, false).await?;
    drop(conn);
    let doc = archive::Doc::Invoice {
        sale_id: id,
        lang: &lang,
    };
    let bytes = archive::fetch_or_store(
        &state,
        &user.ctx,
        doc,
        render_invoice(&state, &issued, &lang),
    )
    .await?;
    let filename = format!("{}.pdf", dto.summary.number.as_deref().unwrap_or("invoice"));
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("inline; filename=\"{filename}\""),
            ),
        ],
        bytes,
    )
        .into_response())
}

async fn invoice_language(conn: &mut PgConnection, customer_id: Uuid) -> ApiResult<String> {
    Ok(sqlx::query_scalar(
        "SELECT coalesce(u.preferred_language::text, 'en') FROM customers c LEFT JOIN users u ON u.id = c.user_id
          WHERE c.id = $1",
    )
    .bind(customer_id)
    .fetch_one(&mut *conn)
    .await?)
}

async fn render_invoice(state: &AppState, dto: &SaleDto, lang: &str) -> ApiResult<Vec<u8>> {
    let customer: (String, Option<String>, Option<String>) =
        sqlx::query_as("SELECT phone, tin, location FROM customers WHERE id = $1")
            .bind(dto.summary.customer_id)
            .fetch_one(&state.db)
            .await?;
    pdf::invoice(dto, lang, customer).await
}

/// Archives a just-posted invoice in the customer's language. Runs after the post commits; a
/// failure only means the first download archives it instead.
fn archive_posted(state: AppState, ctx: crate::db::RequestContext, id: Uuid) {
    tokio::spawn(async move {
        let result = async {
            let mut conn = state.db.acquire().await?;
            let dto = load(&mut conn, id, false).await?;
            let lang = invoice_language(&mut conn, dto.summary.customer_id).await?;
            drop(conn);
            let doc = archive::Doc::Invoice {
                sale_id: id,
                lang: &lang,
            };
            archive::fetch_or_store(&state, &ctx, doc, render_invoice(&state, &dto, &lang)).await?;
            ApiResult::Ok(())
        }
        .await;
        if let Err(e) = result {
            tracing::warn!(sale_id = %id, error = ?e, "could not archive the posted invoice");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn d(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }

    #[test]
    fn split_is_proportional_and_exact() {
        let parts = split(d("100.00"), &[d("1"), d("1"), d("1")]);
        assert_eq!(parts, vec![d("33.33"), d("33.33"), d("33.34")]);
        assert_eq!(parts.iter().copied().sum::<Decimal>(), d("100.00"));
        assert_eq!(split(d("10"), &[d("0"), d("0")]), vec![d("0"), d("0")]);
        assert_eq!(split(d("0"), &[d("5"), d("5")]), vec![d("0"), d("0")]);
    }

    #[test]
    fn rounding_is_half_away_from_zero() {
        assert_eq!(round2(d("0.125")), d("0.13"));
        assert_eq!(round2(d("2.675")), d("2.68"));
    }
}
