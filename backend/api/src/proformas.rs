//! Proformas (quotes). Only marketers issue them; issuing never touches stock, debt or revenue.

use std::collections::HashSet;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use chrono::{DateTime, Duration, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{
    AppState, archive,
    auth::{AuthUser, Role},
    customers::{self, CustomerInput},
    db,
    error::{ApiError, ApiResult},
    pagination::{Page, PageParams, like},
    pdf,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/proformas", get(list).post(create))
        .route("/proformas/{id}", get(get_one))
        .route("/proformas/{id}/cancel", post(cancel))
        .route("/proformas/{id}/pdf", get(download_pdf))
}

pub const MAX_VALID_DAYS: i64 = 365;

#[derive(Serialize, sqlx::FromRow)]
pub struct ProformaSummary {
    pub id: Uuid,
    pub number: String,
    pub customer_id: Uuid,
    pub customer_name: String,
    pub company_name: Option<String>,
    pub marketer_id: Uuid,
    pub marketer_name: String,
    pub language: String,
    pub issued_at: DateTime<Utc>,
    pub valid_until: DateTime<Utc>,
    pub cancelled_at: Option<DateTime<Utc>>,
    pub notes: Option<String>,
    /// PENDING, PARTIALLY_CONVERTED, CONVERTED, EXPIRED or CANCELLED.
    pub status: String,
    pub total: Decimal,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct ProformaLine {
    pub id: Uuid,
    pub product_id: Uuid,
    pub sku: String,
    pub product_name_en: String,
    pub product_name_rw: String,
    pub unit: String,
    pub qty: Decimal,
    pub unit_price: Decimal,
    pub line_total: Decimal,
    pub available_qty_at_issue: Decimal,
    /// Quoted quantity above what was available when issued.
    pub shortage_at_issue: Decimal,
    pub converted_qty: Decimal,
    pub remaining_qty: Decimal,
}

#[derive(Serialize)]
pub struct ProformaDto {
    #[serde(flatten)]
    pub summary: ProformaSummary,
    pub customer_phone: String,
    pub customer_tin: Option<String>,
    pub customer_location: Option<String>,
    pub customer_email: Option<String>,
    pub lines: Vec<ProformaLine>,
    /// Sales that convert this proforma's lines; omitted for marketers, who cannot see sales.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sales: Option<Vec<LinkedSale>>,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct LinkedSale {
    pub id: Uuid,
    pub number: Option<String>,
    pub status: String,
    pub store_name: String,
    pub total: Decimal,
    pub created_at: DateTime<Utc>,
}

const SELECT_PROFORMA: &str = "
    SELECT p.id, p.number, p.customer_id, c.full_name AS customer_name, c.company_name, p.marketer_id,
           m.full_name AS marketer_name, p.language::text AS language, p.issued_at, p.valid_until, p.cancelled_at,
           p.notes, ps.status,
           (SELECT coalesce(sum(line_total), 0) FROM proforma_items WHERE proforma_id = p.id)::numeric(18,2) AS total
      FROM proformas p
      JOIN customers c ON c.id = p.customer_id
      JOIN users m ON m.id = p.marketer_id
      JOIN proforma_status ps ON ps.proforma_id = p.id";

/// Marketers see their own proformas; admins and managers (to convert them into sales) see all.
fn marketer_scope(user: &AuthUser) -> ApiResult<Option<Uuid>> {
    match user.role {
        Role::Marketer => Ok(Some(user.id)),
        Role::Admin | Role::StoreManager => Ok(None),
        Role::Customer => Err(ApiError::Forbidden),
    }
}

pub async fn load(conn: &mut PgConnection, id: Uuid) -> ApiResult<ProformaDto> {
    let summary: Option<ProformaSummary> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_PROFORMA} WHERE p.id = $1"
    )))
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let summary = summary.ok_or(ApiError::NotFound)?;
    let (customer_phone, customer_tin, customer_location, customer_email): (
        String,
        Option<String>,
        Option<String>,
        Option<String>,
    ) = sqlx::query_as("SELECT phone, tin, location, email FROM customers WHERE id = $1")
        .bind(summary.customer_id)
        .fetch_one(&mut *conn)
        .await?;
    let lines = sqlx::query_as(
        "SELECT pi.id, pi.product_id, pr.sku, pr.name_en AS product_name_en, pr.name_rw AS product_name_rw, pr.unit,
                pi.qty, pi.unit_price, pi.line_total, pi.available_qty_at_issue,
                greatest(pi.qty - pi.available_qty_at_issue, 0)::numeric(18,3) AS shortage_at_issue,
                lp.converted::numeric(18,3) AS converted_qty,
                greatest(pi.qty - lp.converted, 0)::numeric(18,3) AS remaining_qty
           FROM proforma_items pi
           JOIN products pr ON pr.id = pi.product_id
           JOIN proforma_line_progress lp ON lp.proforma_item_id = pi.id
          WHERE pi.proforma_id = $1
          ORDER BY lower(pr.name_en)",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(ProformaDto {
        summary,
        customer_phone,
        customer_tin,
        customer_location,
        customer_email,
        lines,
        sales: None,
    })
}

async fn load_scoped(state: &AppState, user: &AuthUser, id: Uuid) -> ApiResult<ProformaDto> {
    let scope = marketer_scope(user)?;
    let dto = load(&mut *state.db.acquire().await?, id).await?;
    if scope.is_some_and(|m| m != dto.summary.marketer_id) {
        return Err(ApiError::NotFound);
    }
    Ok(dto)
}

#[derive(Deserialize)]
pub struct ListQuery {
    /// Matches proforma number, customer name, company, phone or TIN.
    pub q: Option<String>,
    pub customer_id: Option<Uuid>,
    pub marketer_id: Option<Uuid>,
    pub status: Option<String>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<ListQuery>,
) -> ApiResult<Json<Page<ProformaSummary>>> {
    let marketer = marketer_scope(&user)?.or(f.marketer_id);
    let pg = PageParams {
        page: f.page,
        per_page: f.per_page,
    };
    let search = like(&f.q);
    let filter = "WHERE ($1::uuid IS NULL OR p.marketer_id = $1)
                    AND ($2::uuid IS NULL OR p.customer_id = $2)
                    AND ($3::text IS NULL OR ps.status = $3)
                    AND ($4::text IS NULL OR lower(p.number) LIKE $4 OR lower(c.full_name) LIKE $4
                         OR lower(coalesce(c.company_name, '')) LIKE $4 OR c.phone LIKE $4
                         OR lower(coalesce(c.tin, '')) LIKE $4)";
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM proformas p JOIN customers c ON c.id = p.customer_id
           JOIN proforma_status ps ON ps.proforma_id = p.id {filter}"
    )))
    .bind(marketer)
    .bind(f.customer_id)
    .bind(&f.status)
    .bind(&search)
    .fetch_one(&state.db)
    .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_PROFORMA} {filter} ORDER BY p.issued_at DESC LIMIT $5 OFFSET $6"
    )))
    .bind(marketer)
    .bind(f.customer_id)
    .bind(&f.status)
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
) -> ApiResult<Json<ProformaDto>> {
    let mut dto = load_scoped(&state, &user, id).await?;
    if user.role != Role::Marketer {
        // Managers see other stores' sales only once posted, as on the sales list.
        let own_store = if user.role == Role::StoreManager {
            user.store_id
        } else {
            None
        };
        dto.sales = Some(
            sqlx::query_as(
                "SELECT s.id, s.number, s.status::text AS status, st.name AS store_name, s.total, s.created_at
                   FROM sales s JOIN stores st ON st.id = s.store_id
                  WHERE EXISTS (SELECT 1 FROM sale_items si JOIN proforma_items pi ON pi.id = si.proforma_item_id
                                 WHERE si.sale_id = s.id AND pi.proforma_id = $1)
                    AND ($2::uuid IS NULL OR s.status <> 'DRAFT' OR s.store_id = $2)
                  ORDER BY s.created_at",
            )
            .bind(id)
            .bind(own_store)
            .fetch_all(&state.db)
            .await?,
        );
    }
    Ok(Json(dto))
}

#[derive(Deserialize)]
pub struct LineInput {
    pub product_id: Uuid,
    pub qty: Decimal,
}

#[derive(Deserialize)]
pub struct CreateProforma {
    /// An existing customer, or `new_customer` to register one with this proforma.
    pub customer_id: Option<Uuid>,
    pub new_customer: Option<CustomerInput>,
    pub language: Option<String>,
    /// Defaults to the `proforma.validity_days` setting (30).
    pub valid_days: Option<i64>,
    pub notes: Option<String>,
    pub items: Vec<LineInput>,
    /// Website quote request this proforma answers; it is marked handled and linked.
    pub quote_request_id: Option<Uuid>,
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CreateProforma>,
) -> ApiResult<(StatusCode, Json<ProformaDto>)> {
    user.require(&[Role::Marketer])?;
    if req.items.is_empty() {
        return Err(ApiError::validation(
            "proforma_empty",
            "items",
            "add at least one product",
        ));
    }
    if req.items.len() > 200 {
        return Err(ApiError::validation(
            "too_many_items",
            "items",
            "at most 200 products per proforma",
        ));
    }
    let mut seen = HashSet::new();
    for item in &req.items {
        if item.qty <= Decimal::ZERO || item.qty.scale() > 3 {
            return Err(ApiError::validation(
                "invalid_quantity",
                "qty",
                "quantity must be positive with at most 3 decimals",
            ));
        }
        if !seen.insert(item.product_id) {
            return Err(ApiError::validation(
                "duplicate_product",
                "items",
                "each product may appear once",
            ));
        }
    }
    let language = req.language.as_deref().unwrap_or("en");
    if !matches!(language, "en" | "rw") {
        return Err(ApiError::validation(
            "invalid_language",
            "language",
            "language must be en or rw",
        ));
    }

    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let valid_days = match req.valid_days {
        Some(d) => d,
        None => {
            let v: Option<serde_json::Value> = sqlx::query_scalar(
                "SELECT value FROM settings WHERE key = 'proforma.validity_days'",
            )
            .fetch_optional(&mut *tx)
            .await?;
            v.and_then(|v| v.as_i64()).unwrap_or(30)
        }
    };
    if !(1..=MAX_VALID_DAYS).contains(&valid_days) {
        return Err(ApiError::validation(
            "invalid_validity",
            "valid_days",
            "validity must be 1–365 days",
        ));
    }

    let customer = match (req.customer_id, &req.new_customer) {
        (Some(id), None) => {
            let active: Option<bool> =
                sqlx::query_scalar("SELECT is_active FROM customers WHERE id = $1")
                    .bind(id)
                    .fetch_optional(&mut *tx)
                    .await?;
            if active != Some(true) {
                return Err(ApiError::validation(
                    "customer_not_found",
                    "customer_id",
                    "customer does not exist or is inactive",
                ));
            }
            id
        }
        (None, Some(new)) => customers::insert(&mut tx, new, user.id).await?,
        _ => {
            return Err(ApiError::validation(
                "customer_required",
                "customer_id",
                "choose a customer or register a new one",
            ));
        }
    };

    let now: DateTime<Utc> = sqlx::query_scalar("SELECT now()")
        .fetch_one(&mut *tx)
        .await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO proformas (number, customer_id, marketer_id, language, issued_at, valid_until, notes)
         VALUES (next_document_number('PRO'), $1, $2, $3::app_language, $4, $5, $6) RETURNING id",
    )
    .bind(customer)
    .bind(user.id)
    .bind(language)
    .bind(now)
    .bind(now + Duration::days(valid_days))
    .bind(req.notes.as_deref().map(str::trim).filter(|n| !n.is_empty()))
    .fetch_one(&mut *tx)
    .await?;

    for item in &req.items {
        let row: Option<(bool, Option<Uuid>, Option<Decimal>, Decimal)> = sqlx::query_as(
            "SELECT p.is_active, cp.id, cp.price, pa.quantity
               FROM products p
               JOIN product_availability pa ON pa.product_id = p.id
               LEFT JOIN LATERAL (
                   SELECT id, price FROM product_prices
                    WHERE product_id = p.id AND valid_from <= now() AND (valid_to IS NULL OR valid_to > now())
               ) cp ON true
              WHERE p.id = $1",
        )
        .bind(item.product_id)
        .fetch_optional(&mut *tx)
        .await?;
        let (price_id, price, available) = match row {
            Some((true, Some(pid), Some(price), qty)) => (pid, price, qty),
            Some((true, _, _, _)) => {
                return Err(ApiError::conflict(
                    "no_price",
                    "a product on the quote has no current price",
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
        sqlx::query(
            "INSERT INTO proforma_items (proforma_id, product_id, price_id, qty, unit_price, line_total, available_qty_at_issue)
             VALUES ($1, $2, $3, $4, $5, round($4 * $5, 2), $6)",
        )
        .bind(id)
        .bind(item.product_id)
        .bind(price_id)
        .bind(item.qty)
        .bind(price)
        .bind(available.max(Decimal::ZERO))
        .execute(&mut *tx)
        .await?;
    }
    if let Some(quote) = req.quote_request_id {
        let linked: Option<Uuid> = sqlx::query_scalar(
            "UPDATE quote_requests
                SET status = 'HANDLED', handled_by = coalesce(handled_by, $2), handled_at = coalesce(handled_at, now()), proforma_id = $3
              WHERE id = $1 AND proforma_id IS NULL
             RETURNING id",
        )
        .bind(quote)
        .bind(user.id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        if linked.is_none() {
            return Err(ApiError::conflict(
                "quote_already_converted",
                "this quote request already has a proforma or does not exist",
            ));
        }
    }
    let dto = load(&mut tx, id).await?;
    tx.commit().await?;
    let (archive_state, ctx) = (state.clone(), user.ctx.clone());
    // Archived after commit; on failure the first download archives it instead.
    tokio::spawn(async move {
        let result = async {
            let issued = load(&mut *archive_state.db.acquire().await?, id).await?;
            let doc = archive::Doc::Proforma { proforma_id: id };
            let pdf =
                archive::fetch_or_store(&archive_state, &ctx, doc, pdf::proforma(&issued)).await?;
            Ok::<_, ApiError>((issued, pdf))
        }
        .await;
        match result {
            Ok((issued, pdf)) => {
                let to: Vec<String> = issued.customer_email.iter().cloned().collect();
                let name = issued
                    .summary
                    .company_name
                    .as_deref()
                    .unwrap_or(&issued.summary.customer_name);
                for addr in to {
                    let email = crate::email::templates::proforma(
                        &addr,
                        &issued.summary.language,
                        &issued.summary.number,
                        name,
                        pdf.to_vec(),
                    );
                    if let Err(e) = archive_state.mailer.send(email).await {
                        tracing::error!(proforma_id = %id, error = %e, "could not email the proforma");
                    }
                }
            }
            Err(e) => {
                tracing::warn!(proforma_id = %id, error = ?e, "could not archive or email the proforma")
            }
        }
    });
    Ok((StatusCode::CREATED, Json(dto)))
}

/// Cancels an unconverted proforma. The issuing marketer or an admin may cancel.
async fn cancel(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ProformaDto>> {
    user.require(&[Role::Marketer, Role::Admin])?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let row: Option<(Uuid, Option<DateTime<Utc>>)> =
        sqlx::query_as("SELECT marketer_id, cancelled_at FROM proformas WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    let (marketer, cancelled) = row.ok_or(ApiError::NotFound)?;
    if user.role == Role::Marketer && marketer != user.id {
        return Err(ApiError::NotFound);
    }
    if cancelled.is_some() {
        return Err(ApiError::conflict(
            "already_cancelled",
            "this proforma is already cancelled",
        ));
    }
    sqlx::query("UPDATE proformas SET cancelled_at = now(), cancelled_by = $2 WHERE id = $1")
        .bind(id)
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    let dto = load(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

async fn download_pdf(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<impl IntoResponse> {
    let dto = load_scoped(&state, &user, id).await?;
    let filename = format!("{}.pdf", dto.summary.number);
    let doc = archive::Doc::Proforma { proforma_id: id };
    let bytes = archive::fetch_or_store(&state, &user.ctx, doc, pdf::proforma(&dto)).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("inline; filename=\"{filename}\""),
            ),
        ],
        bytes,
    ))
}
