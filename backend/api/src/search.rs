//! Finds an operation by its document number (INV, PRO, PAY, TRF, PUR, EXP). Results follow the
//! same visibility as each document's own page.

use axum::{
    Json, Router,
    extract::{Query, State},
    routing::get,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    AppState,
    auth::{AuthUser, Role},
    error::ApiResult,
    pagination::like,
};

const MIN_CHARS: usize = 2;
const MAX_CHARS: usize = 40;

pub fn router() -> Router<AppState> {
    Router::new().route("/search", get(search))
}

#[derive(Deserialize)]
struct SearchQuery {
    q: Option<String>,
}

#[derive(Serialize, sqlx::FromRow)]
struct Hit {
    /// sale, proforma, payment, transfer, purchase or expense.
    kind: String,
    id: Uuid,
    number: String,
    /// Customer, supplier, category or route of the transfer.
    detail: String,
    amount: Option<Decimal>,
}

async fn search(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<SearchQuery>,
) -> ApiResult<Json<Vec<Hit>>> {
    let chars = f.q.as_deref().map_or(0, |q| q.trim().chars().count());
    if !(MIN_CHARS..=MAX_CHARS).contains(&chars) {
        return Ok(Json(vec![]));
    }
    let admin = user.role == Role::Admin;
    let manager = user.role == Role::StoreManager;
    let customer = user.role == Role::Customer;
    let hits = sqlx::query_as(
        "SELECT kind, id, number, detail, amount FROM (
             SELECT 'sale' AS kind, s.id, s.number, coalesce(c.company_name, c.full_name) AS detail,
                    s.total AS amount, s.posted_at AS at
               FROM sales s JOIN customers c ON c.id = s.customer_id
              WHERE lower(s.number) LIKE $1 AND s.status <> 'DRAFT'
                AND ($2 OR $3 OR ($4 AND c.user_id = $5))
             UNION ALL
             SELECT 'proforma', p.id, p.number, coalesce(c.company_name, c.full_name),
                    (SELECT sum(line_total) FROM proforma_items WHERE proforma_id = p.id), p.issued_at
               FROM proformas p JOIN customers c ON c.id = p.customer_id
              WHERE lower(p.number) LIKE $1 AND NOT $4
             UNION ALL
             SELECT 'payment', pa.id, pa.number, coalesce(c.company_name, c.full_name), pa.amount, pa.paid_at
               FROM payments pa JOIN customers c ON c.id = pa.customer_id
              WHERE lower(pa.number) LIKE $1 AND ($2 OR $3 OR ($4 AND c.user_id = $5))
             UNION ALL
             SELECT 'transfer', t.id, t.number, a.name || ' → ' || b.name, NULL, t.posted_at
               FROM transfers t JOIN stores a ON a.id = t.from_store_id JOIN stores b ON b.id = t.to_store_id
              WHERE lower(t.number) LIKE $1 AND ($2 OR ($3 AND $6 IN (t.from_store_id, t.to_store_id)))
             UNION ALL
             SELECT 'purchase', pu.id, pu.number, su.company_name, NULL, pu.created_at
               FROM purchases pu JOIN suppliers su ON su.id = pu.supplier_id
              WHERE lower(pu.number) LIKE $1 AND $2
             UNION ALL
             SELECT 'expense', e.id, e.number, ec.name_en, e.amount, e.created_at
               FROM expenses e JOIN expense_categories ec ON ec.id = e.category_id
              WHERE lower(e.number) LIKE $1 AND ($2 OR ($3 AND e.store_id = $6))
         ) x ORDER BY at DESC NULLS LAST, number LIMIT 10",
    )
    .bind(like(&f.q))
    .bind(admin)
    .bind(manager)
    .bind(customer)
    .bind(user.id)
    .bind(user.store_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(hits))
}
