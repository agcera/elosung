//! Customer payments, allocated to posted invoices, plus customer debt views.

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
use sqlx::PgConnection;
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
        .route("/payments", get(list).post(create))
        .route("/payments/{id}", get(get_one))
        .route("/payments/{id}/reverse", post(reverse))
        .route("/customers/{id}/statement", get(statement))
        .route("/debts", get(debts))
        .route("/me/statement", get(my_statement))
}

const RECORDERS: &[Role] = &[Role::Admin, Role::StoreManager];
const METHODS: &[&str] = &["CASH", "BANK", "MOBILE_MONEY", "CHEQUE"];

#[derive(Serialize, sqlx::FromRow)]
pub struct PaymentSummary {
    pub id: Uuid,
    pub number: String,
    pub customer_id: Uuid,
    pub customer_name: String,
    pub store_id: Uuid,
    pub store_name: String,
    pub amount: Decimal,
    pub method: String,
    pub external_ref: Option<String>,
    pub paid_at: DateTime<Utc>,
    pub status: String,
    pub notes: Option<String>,
    pub recorded_by: Uuid,
    pub recorded_by_name: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct AllocationDto {
    pub sale_id: Uuid,
    pub invoice_number: String,
    pub amount: Decimal,
}

#[derive(Serialize)]
pub struct PaymentDto {
    #[serde(flatten)]
    pub summary: PaymentSummary,
    pub allocations: Vec<AllocationDto>,
    pub reversal_reason: Option<String>,
}

const SELECT_PAYMENT: &str = "
    SELECT p.id, p.number, p.customer_id, c.full_name AS customer_name, p.store_id, st.name AS store_name,
           p.amount, p.method::text AS method, p.external_ref, p.paid_at, p.status::text AS status, p.notes,
           p.recorded_by, u.full_name AS recorded_by_name, p.created_at
      FROM payments p
      JOIN customers c ON c.id = p.customer_id
      JOIN stores st ON st.id = p.store_id
      JOIN users u ON u.id = p.recorded_by";

async fn load(conn: &mut PgConnection, id: Uuid) -> ApiResult<PaymentDto> {
    let summary: Option<PaymentSummary> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_PAYMENT} WHERE p.id = $1"
    )))
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let summary = summary.ok_or(ApiError::NotFound)?;
    let allocations = sqlx::query_as(
        "SELECT a.sale_id, s.number AS invoice_number, a.amount FROM payment_allocations a
           JOIN sales s ON s.id = a.sale_id WHERE a.payment_id = $1 ORDER BY s.posted_at, s.number",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let reversal_reason =
        sqlx::query_scalar("SELECT reason FROM payment_reversals WHERE payment_id = $1")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    Ok(PaymentDto {
        summary,
        allocations,
        reversal_reason,
    })
}

async fn own_customer(conn: &mut PgConnection, user: &AuthUser) -> ApiResult<Uuid> {
    let id: Option<Uuid> = sqlx::query_scalar("SELECT id FROM customers WHERE user_id = $1")
        .bind(user.id)
        .fetch_optional(conn)
        .await?;
    id.ok_or(ApiError::NotFound)
}

#[derive(Deserialize, Serialize)]
pub struct AllocationInput {
    pub sale_id: Uuid,
    pub amount: Decimal,
}

#[derive(Deserialize, Serialize)]
pub struct PaymentInput {
    pub customer_id: Uuid,
    /// Required for admins; managers record at their own store.
    pub store_id: Option<Uuid>,
    pub amount: Decimal,
    pub method: String,
    pub external_ref: Option<String>,
    /// Defaults to now; cannot be in the future.
    pub paid_at: Option<DateTime<Utc>>,
    pub notes: Option<String>,
    /// Omit to settle the customer's oldest open invoices first.
    pub allocations: Option<Vec<AllocationInput>>,
}

fn money_ok(v: Decimal) -> bool {
    v > Decimal::ZERO && v.scale() <= 2
}

/// Records a payment and allocates all of it to the customer's posted invoices.
/// A payment cannot exceed what the customer owes. Send an `Idempotency-Key` header.
async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Json(req): Json<PaymentInput>,
) -> ApiResult<Response> {
    user.require(RECORDERS)?;
    let key = idempotency::key(&headers)?;
    let store = match user.role {
        Role::Admin => req.store_id.ok_or_else(|| {
            ApiError::validation(
                "required",
                "store_id",
                "choose the store receiving the payment",
            )
        })?,
        _ => {
            let own = user.store_id.ok_or(ApiError::Forbidden)?;
            if req.store_id.is_some_and(|s| s != own) {
                return Err(ApiError::Forbidden);
            }
            own
        }
    };
    if !money_ok(req.amount) {
        return Err(ApiError::validation(
            "invalid_amount",
            "amount",
            "a positive amount with at most 2 decimals",
        ));
    }
    if !METHODS.contains(&req.method.as_str()) {
        return Err(ApiError::validation(
            "invalid_method",
            "method",
            "CASH, BANK, MOBILE_MONEY or CHEQUE",
        ));
    }
    let paid_at = req.paid_at.unwrap_or_else(Utc::now);
    if paid_at > Utc::now() + chrono::Duration::minutes(5) {
        return Err(ApiError::validation(
            "future_date",
            "paid_at",
            "the payment date cannot be in the future",
        ));
    }

    let mut tx = db::begin(&state.db, &user.ctx).await?;
    if let Some(k) = &key
        && let Begin::Replay(status, body) =
            idempotency::begin(&mut tx, user.id, k, "POST /payments", &req).await?
    {
        return Ok((status, Json(body)).into_response());
    }

    // Lock the customer's open invoices so concurrent payments cannot over-allocate.
    let open: Vec<(Uuid, Decimal)> = sqlx::query_as(
        "SELECT ib.sale_id, ib.balance FROM invoice_balances ib
          WHERE ib.customer_id = $1 AND ib.balance > 0
            AND ib.sale_id IN (SELECT id FROM sales WHERE customer_id = $1 AND status = 'POSTED' FOR UPDATE)
          ORDER BY ib.posted_at, ib.number",
    )
    .bind(req.customer_id)
    .fetch_all(&mut *tx)
    .await?;
    let owed: Decimal = open.iter().map(|(_, b)| *b).sum();
    if req.amount > owed {
        return Err(ApiError::conflict(
            "overpayment",
            format!("the customer owes {owed}; record at most that amount"),
        ));
    }

    let plan: Vec<(Uuid, Decimal)> = match &req.allocations {
        Some(list) => {
            let mut total = Decimal::ZERO;
            for (i, a) in list.iter().enumerate() {
                if !money_ok(a.amount) {
                    return Err(ApiError::validation(
                        "invalid_amount",
                        "allocations.amount",
                        "positive amounts only",
                    ));
                }
                if list[..i].iter().any(|b| b.sale_id == a.sale_id) {
                    return Err(ApiError::validation(
                        "duplicate_invoice",
                        "allocations",
                        "list each invoice once",
                    ));
                }
                total += a.amount;
            }
            if total != req.amount {
                return Err(ApiError::validation(
                    "allocation_sum",
                    "allocations",
                    "allocations must add up to the payment amount",
                ));
            }
            list.iter().map(|a| (a.sale_id, a.amount)).collect()
        }
        None => {
            let mut left = req.amount;
            let mut out = Vec::new();
            for (sale, balance) in &open {
                if left.is_zero() {
                    break;
                }
                let take = left.min(*balance);
                out.push((*sale, take));
                left -= take;
            }
            out
        }
    };

    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO payments (number, customer_id, store_id, amount, method, external_ref, paid_at, notes, recorded_by)
         VALUES (next_document_number('PAY'), $1, $2, $3, $4::payment_method, $5, $6, $7, $8) RETURNING id",
    )
    .bind(req.customer_id)
    .bind(store)
    .bind(req.amount)
    .bind(&req.method)
    .bind(req.external_ref.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .bind(paid_at)
    .bind(req.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .bind(user.id)
    .fetch_one(&mut *tx)
    .await?;
    for (sale, amount) in plan {
        sqlx::query(
            "INSERT INTO payment_allocations (payment_id, sale_id, amount) VALUES ($1, $2, $3)",
        )
        .bind(id)
        .bind(sale)
        .bind(amount)
        .execute(&mut *tx)
        .await?;
    }
    let dto = load(&mut tx, id).await?;
    let body = serde_json::to_value(&dto).map_err(anyhow::Error::from)?;
    if let Some(k) = &key {
        idempotency::finish(&mut tx, user.id, k, StatusCode::CREATED, &body).await?;
    }
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(body)).into_response())
}

#[derive(Deserialize)]
pub struct ReverseInput {
    pub reason: String,
}

async fn reverse(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<ReverseInput>,
) -> ApiResult<Json<PaymentDto>> {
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
        sqlx::query_scalar("SELECT status::text FROM payments WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    match status.as_deref() {
        None => return Err(ApiError::NotFound),
        Some("POSTED") => {}
        Some(_) => {
            return Err(ApiError::conflict(
                "not_posted",
                "this payment is already reversed",
            ));
        }
    }
    sqlx::query(
        "INSERT INTO payment_reversals (payment_id, reason, reversed_by) VALUES ($1, $2, $3)",
    )
    .bind(id)
    .bind(reason)
    .bind(user.id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE payments SET status = 'REVERSED' WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let dto = load(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

/// Admins see every payment; managers see their store's, or one customer's across stores.
async fn get_one(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<PaymentDto>> {
    let mut conn = state.db.acquire().await?;
    let dto = load(&mut conn, id).await?;
    let visible = match user.role {
        Role::Admin | Role::StoreManager => true,
        Role::Customer => own_customer(&mut conn, &user).await? == dto.summary.customer_id,
        Role::Marketer => false,
    };
    if visible {
        Ok(Json(dto))
    } else {
        Err(ApiError::NotFound)
    }
}

#[derive(Deserialize)]
pub struct ListQuery {
    pub customer_id: Option<Uuid>,
    pub store_id: Option<Uuid>,
    pub status: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub q: Option<String>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<ListQuery>,
) -> ApiResult<Json<Page<PaymentSummary>>> {
    user.require(RECORDERS)?;
    let store = match (user.role, f.customer_id) {
        (Role::Admin, _) => f.store_id,
        (_, Some(_)) if f.store_id.is_none() => None,
        _ => user.store_filter(f.store_id)?,
    };
    let pg = PageParams {
        page: f.page,
        per_page: f.per_page,
    };
    let search = like(&f.q);
    let filter = "WHERE ($1::uuid IS NULL OR p.store_id = $1)
                    AND ($2::uuid IS NULL OR p.customer_id = $2)
                    AND ($3::text IS NULL OR p.status::text = $3)
                    AND ($4::date IS NULL OR (p.paid_at AT TIME ZONE 'Africa/Kigali')::date >= $4)
                    AND ($5::date IS NULL OR (p.paid_at AT TIME ZONE 'Africa/Kigali')::date <= $5)
                    AND ($6::text IS NULL OR lower(p.number) LIKE $6 OR lower(c.full_name) LIKE $6
                         OR lower(coalesce(p.external_ref, '')) LIKE $6)";
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM payments p JOIN customers c ON c.id = p.customer_id {filter}"
    )))
    .bind(store)
    .bind(f.customer_id)
    .bind(&f.status)
    .bind(f.from)
    .bind(f.to)
    .bind(&search)
    .fetch_one(&state.db)
    .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_PAYMENT} {filter} ORDER BY p.paid_at DESC, p.number DESC LIMIT $7 OFFSET $8"
    )))
    .bind(store)
    .bind(f.customer_id)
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

// Debts and statements -----------------------------------------------------------

#[derive(Serialize, sqlx::FromRow)]
pub struct OpenInvoice {
    pub sale_id: Uuid,
    pub number: String,
    pub store_id: Uuid,
    pub posted_at: DateTime<Utc>,
    pub total: Decimal,
    pub paid: Decimal,
    pub balance: Decimal,
    pub payment_state: String,
    pub age_days: i32,
}

#[derive(Serialize)]
pub struct Statement {
    pub customer_id: Uuid,
    pub debt: Decimal,
    /// Posted invoices, newest first, with what remains on each.
    pub invoices: Vec<OpenInvoice>,
}

async fn load_statement(conn: &mut PgConnection, customer: Uuid) -> ApiResult<Statement> {
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM customers WHERE id = $1)")
        .bind(customer)
        .fetch_one(&mut *conn)
        .await?;
    if !exists {
        return Err(ApiError::NotFound);
    }
    let invoices: Vec<OpenInvoice> = sqlx::query_as(
        "SELECT sale_id, number, store_id, posted_at, total, paid, balance, payment_state,
                ((now() AT TIME ZONE 'Africa/Kigali')::date - (posted_at AT TIME ZONE 'Africa/Kigali')::date)::int AS age_days
           FROM invoice_balances WHERE customer_id = $1 ORDER BY posted_at DESC",
    )
    .bind(customer)
    .fetch_all(&mut *conn)
    .await?;
    let debt = invoices.iter().map(|i| i.balance).sum();
    Ok(Statement {
        customer_id: customer,
        debt,
        invoices,
    })
}

/// Customer debts are visible to every manager, whatever the store.
async fn statement(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Statement>> {
    user.require(RECORDERS)?;
    Ok(Json(
        load_statement(&mut *state.db.acquire().await?, id).await?,
    ))
}

async fn my_statement(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Statement>> {
    user.require(&[Role::Customer])?;
    let mut conn = state.db.acquire().await?;
    let id = own_customer(&mut conn, &user).await?;
    Ok(Json(load_statement(&mut conn, id).await?))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct DebtRow {
    pub customer_id: Uuid,
    pub full_name: String,
    pub company_name: Option<String>,
    pub phone: String,
    pub debt: Decimal,
    pub open_invoices: i64,
    pub oldest_open: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
pub struct DebtQuery {
    pub q: Option<String>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

/// Customers who owe money, largest debt first.
async fn debts(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<DebtQuery>,
) -> ApiResult<Json<Page<DebtRow>>> {
    user.require(RECORDERS)?;
    let pg = PageParams {
        page: f.page,
        per_page: f.per_page,
    };
    let search = like(&f.q);
    let from = "FROM customer_debts d JOIN customers c ON c.id = d.customer_id
                WHERE d.debt > 0 AND ($1::text IS NULL OR lower(c.full_name) LIKE $1
                      OR lower(coalesce(c.company_name, '')) LIKE $1 OR c.phone LIKE $1)";
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {from}")))
        .bind(&search)
        .fetch_one(&state.db)
        .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT d.customer_id, c.full_name, c.company_name, c.phone, d.debt, d.open_invoices,
                (SELECT min(posted_at) FROM invoice_balances ib WHERE ib.customer_id = d.customer_id AND ib.balance > 0)
                    AS oldest_open
           {from} ORDER BY d.debt DESC, c.full_name LIMIT $2 OFFSET $3"
    )))
    .bind(&search)
    .bind(pg.per_page())
    .bind(pg.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(pg.wrap(items, total)))
}
