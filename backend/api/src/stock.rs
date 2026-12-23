//! Transfers between stores, admin adjustments and stock read models.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use chrono::{DateTime, Utc};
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
        .route("/transfers", get(list_transfers).post(create_transfer))
        .route("/transfers/{id}", get(get_transfer))
        .route("/transfers/{id}/reverse", post(reverse_transfer))
        .route("/stock", get(stock_by_product))
        .route("/stock/batches", get(stock_by_batch))
        .route("/stock/movements", get(list_movements))
        .route("/stock/adjustments", post(create_adjustment))
        .route("/stock/batches/{batch_id}/label", get(batch_label))
}

#[derive(Deserialize)]
pub struct LabelQuery {
    pub copies: Option<u32>,
}

/// Labels for one batch. Managers may print labels only for batches held in their store; no cost is shown.
async fn batch_label(
    State(state): State<AppState>,
    user: AuthUser,
    Path(batch_id): Path<Uuid>,
    Query(q): Query<LabelQuery>,
) -> ApiResult<impl axum::response::IntoResponse> {
    let store = user.store_filter(None)?;
    let copies = q.copies.unwrap_or(1);
    if copies == 0 || copies > crate::procurement::MAX_LABELS {
        return Err(ApiError::validation(
            "invalid_copies",
            "copies",
            "1 to 480 labels",
        ));
    }
    let row: Option<(String, String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT pu.number, p.name_en, b.created_at
           FROM batches b JOIN products p ON p.id = b.product_id JOIN purchases pu ON pu.id = b.purchase_id
          WHERE b.id = $1
            AND ($2::uuid IS NULL OR EXISTS (SELECT 1 FROM store_stock ss WHERE ss.batch_id = b.id AND ss.store_id = $2 AND ss.quantity > 0))",
    )
    .bind(batch_id)
    .bind(store)
    .fetch_optional(&state.db)
    .await?;
    let (purchase_number, product_name, received) = row.ok_or(ApiError::NotFound)?;
    let bytes = crate::pdf::batch_labels(&[crate::pdf::LabelInput {
        purchase_number,
        product_name,
        received,
        copies,
    }])
    .await?;
    Ok((
        [
            (
                axum::http::header::CONTENT_TYPE,
                "application/pdf".to_string(),
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                "inline; filename=\"batch-label.pdf\"".to_string(),
            ),
        ],
        bytes,
    ))
}

fn check_qty(q: Decimal) -> ApiResult<()> {
    if q <= Decimal::ZERO || q.scale() > 3 {
        return Err(ApiError::validation(
            "invalid_quantity",
            "qty",
            "quantity must be positive with at most 3 decimals",
        ));
    }
    Ok(())
}

async fn active_store(conn: &mut PgConnection, id: Uuid, field: &'static str) -> ApiResult<()> {
    let ok: Option<bool> = sqlx::query_scalar("SELECT is_active FROM stores WHERE id = $1")
        .bind(id)
        .fetch_optional(conn)
        .await?;
    if ok != Some(true) {
        return Err(ApiError::validation(
            "store_not_found",
            field,
            "store does not exist or is inactive",
        ));
    }
    Ok(())
}

// Transfers --------------------------------------------------------------------

#[derive(Deserialize, Serialize)]
pub struct TransferLine {
    /// Move from this product's oldest batches first (FIFO).
    pub product_id: Option<Uuid>,
    /// Or move from one specific batch.
    pub batch_id: Option<Uuid>,
    pub qty: Decimal,
}

#[derive(Deserialize, Serialize)]
pub struct CreateTransfer {
    pub from_store_id: Uuid,
    pub to_store_id: Uuid,
    pub notes: Option<String>,
    pub items: Vec<TransferLine>,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct TransferSummary {
    pub id: Uuid,
    pub number: String,
    pub from_store_id: Uuid,
    pub from_store_name: String,
    /// Whether the source is the main store, which managers cannot look up themselves.
    pub from_main: bool,
    pub to_store_id: Uuid,
    pub to_store_name: String,
    pub to_main: bool,
    pub status: String,
    pub notes: Option<String>,
    pub created_by: Uuid,
    pub posted_at: DateTime<Utc>,
    pub reversed_at: Option<DateTime<Utc>>,
    pub reversal_reason: Option<String>,
    pub total_qty: Decimal,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct TransferItemDto {
    pub batch_id: Uuid,
    pub purchase_number: String,
    pub product_id: Uuid,
    pub product_name_en: String,
    pub product_name_rw: String,
    pub qty: Decimal,
}

#[derive(Serialize)]
pub struct TransferDto {
    #[serde(flatten)]
    pub summary: TransferSummary,
    pub items: Vec<TransferItemDto>,
    /// Why reversing would be refused right now: `stock_used` when the receiving store no
    /// longer holds everything it received. `None` when it can be reversed or is not posted.
    pub reversal_block: Option<&'static str>,
}

const SELECT_TRANSFER: &str = "
    SELECT t.id, t.number, t.from_store_id, fs.name AS from_store_name, t.to_store_id, ts.name AS to_store_name,
           fs.store_type = 'MAIN' AS from_main, ts.store_type = 'MAIN' AS to_main,
           t.status::text AS status, t.notes, t.created_by, t.posted_at, t.reversed_at, t.reversal_reason,
           (SELECT coalesce(sum(qty), 0) FROM transfer_items WHERE transfer_id = t.id)::numeric(18,3) AS total_qty
      FROM transfers t JOIN stores fs ON fs.id = t.from_store_id JOIN stores ts ON ts.id = t.to_store_id";

/// Resolves request lines into (batch, qty) pairs from the source store's current stock,
/// locking the stock rows so concurrent transfers or sales cannot double-spend.
async fn allocate(
    conn: &mut PgConnection,
    from: Uuid,
    items: &[TransferLine],
) -> ApiResult<Vec<(Uuid, Decimal)>> {
    fn add(picked: &mut Vec<(Uuid, Decimal)>, batch: Uuid, qty: Decimal) {
        match picked.iter_mut().find(|(b, _)| *b == batch) {
            Some((_, q)) => *q += qty,
            None => picked.push((batch, qty)),
        }
    }
    let mut picked: Vec<(Uuid, Decimal)> = Vec::new();
    for line in items {
        check_qty(line.qty)?;
        match (line.product_id, line.batch_id) {
            (None, Some(batch)) => add(&mut picked, batch, line.qty),
            (Some(product), None) => {
                let rows: Vec<(Uuid, Decimal)> = sqlx::query_as(
                    "SELECT ss.batch_id, ss.quantity FROM store_stock ss JOIN batches b ON b.id = ss.batch_id
                      WHERE ss.store_id = $1 AND b.product_id = $2 AND ss.quantity > 0
                      ORDER BY b.created_at, b.id FOR UPDATE OF ss",
                )
                .bind(from)
                .bind(product)
                .fetch_all(&mut *conn)
                .await?;
                let mut left = line.qty;
                for (batch, available) in rows {
                    if left <= Decimal::ZERO {
                        break;
                    }
                    let already = picked
                        .iter()
                        .find(|(b, _)| *b == batch)
                        .map_or(Decimal::ZERO, |(_, q)| *q);
                    let take = left.min(available - already);
                    if take > Decimal::ZERO {
                        add(&mut picked, batch, take);
                        left -= take;
                    }
                }
                if left > Decimal::ZERO {
                    return Err(ApiError::conflict(
                        "insufficient_stock",
                        "not enough stock in the source store",
                    ));
                }
            }
            _ => {
                return Err(ApiError::validation(
                    "product_or_batch",
                    "items",
                    "give either product_id or batch_id on each line",
                ));
            }
        }
    }
    Ok(picked)
}

/// One-step admin transfer: stock leaves the source and arrives at the destination at once.
/// Send an `Idempotency-Key` header so retries cannot move stock twice.
async fn create_transfer(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Json(req): Json<CreateTransfer>,
) -> ApiResult<Response> {
    user.require(&[Role::Admin])?;
    let key = idempotency::key(&headers)?;
    if req.items.is_empty() {
        return Err(ApiError::validation(
            "transfer_empty",
            "items",
            "add at least one item",
        ));
    }
    if req.from_store_id == req.to_store_id {
        return Err(ApiError::validation(
            "same_store",
            "to_store_id",
            "source and destination must differ",
        ));
    }
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    if let Some(k) = &key
        && let Begin::Replay(status, body) =
            idempotency::begin(&mut tx, user.id, k, "POST /transfers", &req).await?
    {
        return Ok((status, Json(body)).into_response());
    }
    active_store(&mut tx, req.from_store_id, "from_store_id").await?;
    active_store(&mut tx, req.to_store_id, "to_store_id").await?;
    let lines = allocate(&mut tx, req.from_store_id, &req.items).await?;

    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO transfers (number, from_store_id, to_store_id, notes, created_by)
         VALUES (next_document_number('TRF'), $1, $2, $3, $4) RETURNING id",
    )
    .bind(req.from_store_id)
    .bind(req.to_store_id)
    .bind(
        req.notes
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty()),
    )
    .bind(user.id)
    .fetch_one(&mut *tx)
    .await?;
    for (batch, qty) in &lines {
        sqlx::query("INSERT INTO transfer_items (transfer_id, batch_id, qty) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(batch)
            .bind(qty)
            .execute(&mut *tx)
            .await?;
        for (store, kind, change) in [
            (req.from_store_id, "TRANSFER_OUT", -*qty),
            (req.to_store_id, "TRANSFER_IN", *qty),
        ] {
            sqlx::query(
                "INSERT INTO stock_movements (store_id, batch_id, movement_type, qty_change, balance_after, ref_type, ref_id, actor_id)
                 VALUES ($1, $2, $3::movement_type, $4, 0, 'TRANSFER', $5, $6)",
            )
            .bind(store)
            .bind(batch)
            .bind(kind)
            .bind(change)
            .bind(id)
            .bind(user.id)
            .execute(&mut *tx)
            .await?;
        }
    }
    let dto = load_transfer(&mut tx, id).await?;
    let body = serde_json::to_value(&dto).map_err(anyhow::Error::from)?;
    if let Some(k) = &key {
        idempotency::finish(&mut tx, user.id, k, StatusCode::CREATED, &body).await?;
    }
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(body)).into_response())
}

/// Moves every batch back to the source store. Refused (insufficient_stock) when the destination
/// no longer holds the full quantity, for example after selling some of it.
async fn reverse_transfer(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<crate::procurement::ReverseRequest>,
) -> ApiResult<Json<TransferDto>> {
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
    let row: Option<(String, Uuid, Uuid)> = sqlx::query_as(
        "SELECT status::text, from_store_id, to_store_id FROM transfers WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let (status, from, to) = row.ok_or(ApiError::NotFound)?;
    if status != "POSTED" {
        return Err(ApiError::conflict(
            "not_posted",
            "only posted transfers can be reversed",
        ));
    }
    sqlx::query(
        "UPDATE transfers SET status = 'REVERSED', reversed_by = $2, reversed_at = now(), reversal_reason = $3
          WHERE id = $1",
    )
    .bind(id)
    .bind(user.id)
    .bind(&reason)
    .execute(&mut *tx)
    .await?;
    let lines: Vec<(Uuid, Decimal)> = sqlx::query_as(
        "SELECT batch_id, qty FROM transfer_items WHERE transfer_id = $1 ORDER BY batch_id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    for (batch, qty) in lines {
        for (store, change) in [(to, -qty), (from, qty)] {
            sqlx::query(
                "INSERT INTO stock_movements (store_id, batch_id, movement_type, qty_change, balance_after, ref_type, ref_id, actor_id, reason)
                 VALUES ($1, $2, 'TRANSFER_REVERSAL', $3, 0, 'TRANSFER', $4, $5, $6)",
            )
            .bind(store)
            .bind(batch)
            .bind(change)
            .bind(id)
            .bind(user.id)
            .bind(&reason)
            .execute(&mut *tx)
            .await?;
        }
    }
    let dto = load_transfer(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

async fn load_transfer(conn: &mut PgConnection, id: Uuid) -> ApiResult<TransferDto> {
    let summary: Option<TransferSummary> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_TRANSFER} WHERE t.id = $1"
    )))
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let summary = summary.ok_or(ApiError::NotFound)?;
    let items = sqlx::query_as(
        "SELECT i.batch_id, pu.number AS purchase_number, b.product_id, p.name_en AS product_name_en,
                p.name_rw AS product_name_rw, i.qty
           FROM transfer_items i JOIN batches b ON b.id = i.batch_id JOIN products p ON p.id = b.product_id
           JOIN purchases pu ON pu.id = b.purchase_id
          WHERE i.transfer_id = $1 ORDER BY p.name_en, b.created_at, b.id",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let stock_used: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM transfers t
                          JOIN (SELECT batch_id, sum(qty) AS qty FROM transfer_items WHERE transfer_id = $1
                                 GROUP BY batch_id) i ON true
                          LEFT JOIN store_stock ss ON ss.batch_id = i.batch_id AND ss.store_id = t.to_store_id
                         WHERE t.id = $1 AND t.status = 'POSTED' AND coalesce(ss.quantity, 0) < i.qty)",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(TransferDto {
        summary,
        items,
        reversal_block: stock_used.then_some("stock_used"),
    })
}

#[derive(Deserialize)]
pub struct TransferQuery {
    /// Comma-separated; keeps transfers into or out of any of them.
    pub store_ids: Option<String>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

/// Admins see all transfers; managers see those into or out of their store.
async fn list_transfers(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<TransferQuery>,
) -> ApiResult<Json<Page<TransferSummary>>> {
    let own = user.store_filter(None)?;
    let stores = f
        .store_ids
        .as_deref()
        .unwrap_or_default()
        .split(',')
        .filter(|s| !s.is_empty())
        .map(Uuid::parse_str)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| {
            ApiError::validation("store_not_found", "store_ids", "store does not exist")
        })?;
    let pg = PageParams {
        page: f.page,
        per_page: f.per_page,
    };
    let filter = "WHERE ($1::uuid IS NULL OR $1 IN (t.from_store_id, t.to_store_id))
                    AND (cardinality($2::uuid[]) = 0 OR t.from_store_id = ANY($2) OR t.to_store_id = ANY($2))";
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM transfers t {filter}"
    )))
    .bind(own)
    .bind(&stores)
    .fetch_one(&state.db)
    .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_TRANSFER} {filter} ORDER BY t.posted_at DESC LIMIT $3 OFFSET $4"
    )))
    .bind(own)
    .bind(&stores)
    .bind(pg.per_page())
    .bind(pg.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(pg.wrap(items, total)))
}

async fn get_transfer(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<TransferDto>> {
    let store = user.store_filter(None)?;
    let dto = load_transfer(&mut *state.db.acquire().await?, id).await?;
    if let Some(own) = store
        && dto.summary.from_store_id != own
        && dto.summary.to_store_id != own
    {
        return Err(ApiError::NotFound);
    }
    Ok(Json(dto))
}

// Adjustments ------------------------------------------------------------------

#[derive(Deserialize)]
pub struct CreateAdjustment {
    pub store_id: Uuid,
    pub batch_id: Uuid,
    /// Positive adds stock (found), negative removes it (damaged, lost, count correction).
    pub qty_change: Decimal,
    pub reason: String,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct MovementDto {
    pub id: i64,
    pub store_id: Uuid,
    pub store_name: String,
    pub batch_id: Uuid,
    pub purchase_number: String,
    pub product_id: Uuid,
    pub product_name_en: String,
    pub product_name_rw: String,
    pub movement_type: String,
    pub qty_change: Decimal,
    pub balance_after: Decimal,
    pub ref_type: String,
    pub ref_id: Uuid,
    pub ref_number: Option<String>,
    pub actor_id: Uuid,
    pub actor_name: String,
    pub reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

const SELECT_MOVEMENT: &str = "
    SELECT m.id, m.store_id, st.name AS store_name, m.batch_id, pu.number AS purchase_number, b.product_id,
           p.name_en AS product_name_en, p.name_rw AS product_name_rw, m.movement_type::text AS movement_type,
           m.qty_change, m.balance_after, m.ref_type::text AS ref_type, m.ref_id,
           CASE m.ref_type
               WHEN 'PURCHASE' THEN (SELECT number FROM purchases WHERE id = m.ref_id)
               WHEN 'TRANSFER' THEN (SELECT number FROM transfers WHERE id = m.ref_id)
               WHEN 'SALE' THEN (SELECT number FROM sales WHERE id = m.ref_id)
           END AS ref_number,
           m.actor_id, u.full_name AS actor_name, m.reason, m.created_at
      FROM stock_movements m
      JOIN stores st ON st.id = m.store_id
      JOIN batches b ON b.id = m.batch_id
      JOIN purchases pu ON pu.id = b.purchase_id
      JOIN products p ON p.id = b.product_id
      JOIN users u ON u.id = m.actor_id";

/// Admin-only correction of one batch in one store. The ledger keeps the reason.
async fn create_adjustment(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CreateAdjustment>,
) -> ApiResult<(StatusCode, Json<MovementDto>)> {
    user.require(&[Role::Admin])?;
    if req.qty_change.is_zero() || req.qty_change.scale() > 3 {
        return Err(ApiError::validation(
            "invalid_quantity",
            "qty_change",
            "a non-zero quantity with at most 3 decimals",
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
    active_store(&mut tx, req.store_id, "store_id").await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO stock_movements (store_id, batch_id, movement_type, qty_change, balance_after, ref_type, ref_id, actor_id, reason)
         VALUES ($1, $2, 'ADJUSTMENT', $3, 0, 'ADJUSTMENT', $4, $5, $6) RETURNING id",
    )
    .bind(req.store_id)
    .bind(req.batch_id)
    .bind(req.qty_change)
    .bind(Uuid::now_v7())
    .bind(user.id)
    .bind(reason)
    .fetch_one(&mut *tx)
    .await?;
    let dto = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_MOVEMENT} WHERE m.id = $1"
    )))
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(dto)))
}

// Read models ------------------------------------------------------------------

#[derive(Deserialize)]
pub struct StockQuery {
    pub store_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub batch_id: Option<Uuid>,
    /// Product name, or purchase number in the by-purchase view.
    pub q: Option<String>,
    pub in_stock_only: Option<bool>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct StoreProductStock {
    pub store_id: Uuid,
    pub store_name: String,
    pub product_id: Uuid,
    pub product_name_en: String,
    pub product_name_rw: String,
    pub unit: String,
    pub quantity: Decimal,
    pub min_stock: Decimal,
    pub low_stock: bool,
}

/// Quantity per store and product. Managers are limited to their own store.
async fn stock_by_product(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<StockQuery>,
) -> ApiResult<Json<Page<StoreProductStock>>> {
    let store = user.store_filter(f.store_id)?;
    let pg = PageParams {
        page: f.page,
        per_page: f.per_page,
    };
    let search = like(&f.q);
    let base = "
        FROM store_product_stock s
        JOIN stores st ON st.id = s.store_id
        JOIN products p ON p.id = s.product_id
       WHERE ($1::uuid IS NULL OR s.store_id = $1) AND ($2::uuid IS NULL OR s.product_id = $2)
         AND (NOT $3 OR s.quantity > 0)
         AND ($4::text IS NULL OR lower(p.name_en) LIKE $4 OR lower(p.name_rw) LIKE $4)";
    let in_stock = f.in_stock_only.unwrap_or(true);
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {base}")))
        .bind(store)
        .bind(f.product_id)
        .bind(in_stock)
        .bind(&search)
        .fetch_one(&state.db)
        .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT s.store_id, st.name AS store_name, s.product_id, p.name_en AS product_name_en,
                p.name_rw AS product_name_rw, p.unit, s.quantity, p.min_stock, s.quantity < p.min_stock AS low_stock
         {base} ORDER BY st.name, lower(p.name_en) LIMIT $5 OFFSET $6"
    )))
    .bind(store)
    .bind(f.product_id)
    .bind(in_stock)
    .bind(&search)
    .bind(pg.per_page())
    .bind(pg.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(pg.wrap(items, total)))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct BatchStock {
    pub store_id: Uuid,
    pub store_name: String,
    pub batch_id: Uuid,
    pub purchase_number: String,
    pub product_id: Uuid,
    pub product_name_en: String,
    pub product_name_rw: String,
    pub quantity: Decimal,
    pub received_at: DateTime<Utc>,
    /// Cost is shown to admins only.
    pub landed_unit_cost: Option<Decimal>,
}

async fn stock_by_batch(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<StockQuery>,
) -> ApiResult<Json<Page<BatchStock>>> {
    let store = user.store_filter(f.store_id)?;
    let pg = PageParams {
        page: f.page,
        per_page: f.per_page,
    };
    let search = like(&f.q);
    let base = "
        FROM store_stock ss
        JOIN stores st ON st.id = ss.store_id
        JOIN batches b ON b.id = ss.batch_id
        JOIN purchases pu ON pu.id = b.purchase_id
        JOIN products p ON p.id = b.product_id
       WHERE ($1::uuid IS NULL OR ss.store_id = $1) AND ($2::uuid IS NULL OR b.product_id = $2)
         AND (NOT $3 OR ss.quantity > 0)
         AND ($4::text IS NULL OR lower(p.name_en) LIKE $4 OR lower(p.name_rw) LIKE $4 OR lower(pu.number) LIKE $4)";
    let in_stock = f.in_stock_only.unwrap_or(true);
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {base}")))
        .bind(store)
        .bind(f.product_id)
        .bind(in_stock)
        .bind(&search)
        .fetch_one(&state.db)
        .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT ss.store_id, st.name AS store_name, ss.batch_id, pu.number AS purchase_number, b.product_id,
                p.name_en AS product_name_en, p.name_rw AS product_name_rw, ss.quantity,
                b.created_at AS received_at, CASE WHEN $7 THEN b.landed_unit_cost END AS landed_unit_cost
         {base} ORDER BY st.name, lower(p.name_en), b.created_at LIMIT $5 OFFSET $6"
    )))
    .bind(store)
    .bind(f.product_id)
    .bind(in_stock)
    .bind(&search)
    .bind(pg.per_page())
    .bind(pg.offset())
    .bind(user.is_admin())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(pg.wrap(items, total)))
}

/// The stock ledger, newest first. Managers see movements in their own store only.
async fn list_movements(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<StockQuery>,
) -> ApiResult<Json<Page<MovementDto>>> {
    let store = user.store_filter(f.store_id)?;
    let pg = PageParams {
        page: f.page,
        per_page: f.per_page,
    };
    let filter =
        "WHERE ($1::uuid IS NULL OR m.store_id = $1) AND ($2::uuid IS NULL OR b.product_id = $2)
                    AND ($3::uuid IS NULL OR m.batch_id = $3)";
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM stock_movements m JOIN batches b ON b.id = m.batch_id {filter}"
    )))
    .bind(store)
    .bind(f.product_id)
    .bind(f.batch_id)
    .fetch_one(&state.db)
    .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_MOVEMENT} {filter} ORDER BY m.id DESC LIMIT $4 OFFSET $5"
    )))
    .bind(store)
    .bind(f.product_id)
    .bind(f.batch_id)
    .bind(pg.per_page())
    .bind(pg.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(pg.wrap(items, total)))
}
