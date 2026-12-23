//! What customers still owe and when: payment dates on invoices, alerts for dates that are near or
//! past, and reminder emails.

use std::collections::BTreeMap;

use axum::{
    Json, Router,
    extract::{Query, State},
    routing::get,
};
use chrono::{DateTime, Duration, NaiveDate, Timelike, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{
    AppState,
    auth::{AuthUser, Role},
    db::{self, RequestContext},
    email::templates,
    error::{ApiError, ApiResult},
    pagination::{Page, PageParams, like},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/debts", get(customers_owing))
        .route("/debts/due", get(due_soon))
}

const STAFF: &[Role] = &[Role::Admin, Role::StoreManager];
/// Alerts and the first reminder start this many days before the date.
pub const NOTICE_DAYS: i64 = 3;
const MAX_INSTALLMENTS: usize = 36;
/// Reminder emails go out from this hour, Kigali time.
const SEND_FROM_HOUR: u32 = 7;

pub fn kigali_date(t: DateTime<Utc>) -> NaiveDate {
    (t + Duration::hours(2)).date_naive()
}

// Payment dates ----------------------------------------------------------------

#[derive(Deserialize, Serialize, Clone)]
pub struct InstallmentInput {
    pub due_date: NaiveDate,
    pub amount: Decimal,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct InstallmentDto {
    pub due_date: NaiveDate,
    pub amount: Decimal,
    /// What is still unpaid of this installment.
    pub outstanding: Decimal,
}

/// The dates in order, checked to cover exactly `remaining`. Nothing is needed when nothing remains.
fn checked(
    remaining: Decimal,
    installments: &[InstallmentInput],
) -> ApiResult<Vec<InstallmentInput>> {
    if remaining <= Decimal::ZERO {
        return Ok(Vec::new());
    }
    let invalid = |code, message| Err(ApiError::validation(code, "installments", message));
    if installments.is_empty() {
        return invalid(
            "due_date_required",
            "say when the remaining amount will be paid",
        );
    }
    if installments.len() > MAX_INSTALLMENTS {
        return invalid("too_many_installments", "at most 36 installments");
    }
    let mut list = installments.to_vec();
    list.sort_by_key(|i| i.due_date);
    if list[0].due_date < kigali_date(Utc::now()) {
        return invalid("past_due_date", "payment dates cannot be in the past");
    }
    if list.windows(2).any(|w| w[0].due_date == w[1].due_date) {
        return invalid("duplicate_due_date", "use each payment date once");
    }
    if list
        .iter()
        .any(|i| i.amount <= Decimal::ZERO || i.amount.scale() > 2)
    {
        return invalid("invalid_amount", "positive amounts with at most 2 decimals");
    }
    if list.iter().map(|i| i.amount).sum::<Decimal>() != remaining {
        return invalid(
            "installment_sum",
            "installments must add up to the remaining amount",
        );
    }
    Ok(list)
}

/// Replaces the payment dates of `open` invoices (sale, remaining; oldest first) so that together
/// they follow `installments`: the earliest date settles the oldest invoice first.
pub async fn schedule(
    conn: &mut PgConnection,
    user: Uuid,
    open: &[(Uuid, Decimal)],
    installments: &[InstallmentInput],
) -> ApiResult<()> {
    let remaining = open.iter().map(|(_, r)| *r).sum();
    let mut dates = checked(remaining, installments)?.into_iter();
    let mut current = dates.next();
    for (sale, owed) in open.iter().filter(|(_, r)| *r > Decimal::ZERO) {
        sqlx::query("DELETE FROM debt_installments WHERE sale_id = $1")
            .bind(sale)
            .execute(&mut *conn)
            .await?;
        let mut left = *owed;
        while let Some(i) = current.as_mut()
            && left > Decimal::ZERO
        {
            let take = left.min(i.amount);
            insert(conn, *sale, i.due_date, take, user).await?;
            left -= take;
            i.amount -= take;
            if i.amount.is_zero() {
                current = dates.next();
            }
        }
    }
    Ok(())
}

async fn insert(
    conn: &mut PgConnection,
    sale: Uuid,
    due: NaiveDate,
    amount: Decimal,
    user: Uuid,
) -> ApiResult<()> {
    sqlx::query(
        "INSERT INTO debt_installments (sale_id, due_date, amount, created_by) VALUES ($1, $2, $3, $4)",
    )
    .bind(sale)
    .bind(due)
    .bind(amount)
    .bind(user)
    .execute(conn)
    .await?;
    Ok(())
}

/// After a payment is reversed, invoices that were settled without payment dates are due today.
pub async fn due_now_if_undated(
    conn: &mut PgConnection,
    payment: Uuid,
    user: Uuid,
) -> ApiResult<()> {
    sqlx::query(
        "INSERT INTO debt_installments (sale_id, due_date, amount, created_by)
         SELECT ib.sale_id, $2, ib.balance, $3 FROM invoice_balances ib
          WHERE ib.balance > 0
            AND ib.sale_id IN (SELECT sale_id FROM payment_allocations WHERE payment_id = $1)
            AND NOT EXISTS (SELECT 1 FROM debt_installments i WHERE i.sale_id = ib.sale_id)",
    )
    .bind(payment)
    .bind(kigali_date(Utc::now()))
    .bind(user)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn of_sale(conn: &mut PgConnection, sale: Uuid) -> ApiResult<Vec<InstallmentDto>> {
    Ok(sqlx::query_as(
        "SELECT due_date, amount, outstanding FROM open_installments WHERE sale_id = $1 ORDER BY due_date",
    )
    .bind(sale)
    .fetch_all(conn)
    .await?)
}

// Lists ------------------------------------------------------------------------

#[derive(Serialize, sqlx::FromRow)]
pub struct DebtRow {
    pub customer_id: Uuid,
    pub full_name: String,
    pub company_name: Option<String>,
    pub phone: String,
    pub debt: Decimal,
    pub overdue: Decimal,
    pub open_invoices: i64,
    pub oldest_open: Option<DateTime<Utc>>,
    pub next_due: Option<NaiveDate>,
}

#[derive(Deserialize)]
pub struct DebtQuery {
    pub q: Option<String>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

/// Customers who owe money, largest debt first. Every manager sees them, whatever the store.
async fn customers_owing(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<DebtQuery>,
) -> ApiResult<Json<Page<DebtRow>>> {
    user.require(STAFF)?;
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
                    AS oldest_open,
                (SELECT min(o.due_date) FROM open_installments o JOIN sales s ON s.id = o.sale_id
                  WHERE s.customer_id = d.customer_id AND o.outstanding > 0) AS next_due,
                (SELECT coalesce(sum(o.outstanding), 0) FROM open_installments o JOIN sales s ON s.id = o.sale_id
                  WHERE s.customer_id = d.customer_id AND o.due_date < $4)::numeric(18,2) AS overdue
           {from} ORDER BY d.debt DESC, c.full_name LIMIT $2 OFFSET $3"
    )))
    .bind(&search)
    .bind(pg.per_page())
    .bind(pg.offset())
    .bind(kigali_date(Utc::now()))
    .fetch_all(&state.db)
    .await?;
    Ok(Json(pg.wrap(items, total)))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct DueRow {
    pub sale_id: Uuid,
    pub number: String,
    pub customer_id: Uuid,
    pub customer_name: String,
    pub company_name: Option<String>,
    pub phone: String,
    pub store_id: Uuid,
    pub store_name: String,
    pub due_date: NaiveDate,
    pub outstanding: Decimal,
    /// Negative once the date has passed.
    pub days_left: i32,
}

#[derive(Deserialize)]
pub struct DueQuery {
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

/// Installments past due or due within `NOTICE_DAYS`, oldest date first. Managers see the invoices
/// of their own store.
async fn due_soon(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<DueQuery>,
) -> ApiResult<Json<Page<DueRow>>> {
    user.require(STAFF)?;
    let store = user.store_filter(None)?;
    let pg = PageParams {
        page: f.page,
        per_page: f.per_page,
    };
    let today = kigali_date(Utc::now());
    let from = "FROM open_installments o JOIN sales s ON s.id = o.sale_id
                WHERE o.outstanding > 0 AND o.due_date <= $1 AND ($2::uuid IS NULL OR s.store_id = $2)";
    let until = today + Duration::days(NOTICE_DAYS);
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {from}")))
        .bind(until)
        .bind(store)
        .fetch_one(&state.db)
        .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT x.sale_id, x.number, x.customer_id, c.full_name AS customer_name, c.company_name, c.phone,
                x.store_id, st.name AS store_name, x.due_date, x.outstanding, (x.due_date - $3) AS days_left
           FROM (SELECT o.sale_id, s.number, s.customer_id, s.store_id, o.due_date, o.outstanding {from}) x
           JOIN customers c ON c.id = x.customer_id
           JOIN stores st ON st.id = x.store_id
          ORDER BY x.due_date, x.number LIMIT $4 OFFSET $5"
    )))
    .bind(until)
    .bind(store)
    .bind(today)
    .bind(pg.per_page())
    .bind(pg.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(pg.wrap(items, total)))
}

/// How many installments `due_soon` lists, for the menu badge.
pub async fn due_count(db: &sqlx::PgPool, store: Option<Uuid>) -> ApiResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM open_installments o JOIN sales s ON s.id = o.sale_id
          WHERE o.outstanding > 0 AND o.due_date <= $1 AND ($2::uuid IS NULL OR s.store_id = $2)",
    )
    .bind(kigali_date(Utc::now()) + Duration::days(NOTICE_DAYS))
    .bind(store)
    .fetch_one(db)
    .await?)
}

// Reminders --------------------------------------------------------------------

#[derive(sqlx::FromRow, Clone)]
struct Due {
    recipient: String,
    language: String,
    to_customer: bool,
    sale_id: Uuid,
    number: String,
    customer: String,
    phone: String,
    store: String,
    due_date: NaiveDate,
    remind_on: NaiveDate,
    outstanding: Decimal,
}

/// One line of a reminder email.
pub struct ReminderLine {
    pub number: String,
    pub customer: String,
    pub phone: String,
    pub store: String,
    pub due_date: NaiveDate,
    pub outstanding: Decimal,
}

/// The latest reminder that has come up for each open installment: `NOTICE_DAYS` before, on the
/// day, then every 7 days. Reminders dated on or before the day the plan was made are skipped.
const DUE_REMINDERS: &str = "
    WITH due AS (
        SELECT o.sale_id, o.due_date, o.outstanding, s.number, s.store_id, s.customer_id,
               (o.created_at AT TIME ZONE 'Africa/Kigali')::date AS planned_on,
               CASE WHEN $1 < o.due_date THEN o.due_date - $2
                    ELSE o.due_date + 7 * (($1 - o.due_date) / 7) END AS remind_on
          FROM open_installments o JOIN sales s ON s.id = o.sale_id
         WHERE o.outstanding > 0 AND o.due_date - $2 <= $1
    ), recipients AS (
        SELECT d.sale_id, d.due_date, lower(u.email) AS recipient, u.preferred_language::text AS language,
               false AS to_customer
          FROM due d JOIN users u
            ON u.role = 'ADMIN' OR (u.role = 'STORE_MANAGER' AND u.store_id = d.store_id)
         WHERE u.is_active AND u.login_enabled AND u.email IS NOT NULL
        UNION
        SELECT d.sale_id, d.due_date, lower(c.email), coalesce(u.preferred_language::text, 'en'), true
          FROM due d JOIN customers c ON c.id = d.customer_id LEFT JOIN users u ON u.id = c.user_id
         WHERE c.is_active AND c.email IS NOT NULL
    )
    SELECT r.recipient, r.language, r.to_customer, d.sale_id, d.number,
           coalesce(c.company_name, c.full_name) AS customer, c.phone, st.name AS store,
           d.due_date, d.remind_on, d.outstanding
      FROM recipients r
      JOIN due d ON d.sale_id = r.sale_id AND d.due_date = r.due_date
      JOIN customers c ON c.id = d.customer_id
      JOIN stores st ON st.id = d.store_id
     WHERE d.remind_on > d.planned_on
       AND NOT EXISTS (SELECT 1 FROM debt_reminders m
                        WHERE m.sale_id = d.sale_id AND m.due_date = d.due_date
                          AND m.remind_on = d.remind_on AND m.recipient = r.recipient)
     ORDER BY d.due_date, d.number";

/// Emails every reminder that has come up by `today` and was not sent yet, one message per
/// recipient. Returns how many messages were sent. A failed message is tried again next time.
pub async fn send_reminders(state: &AppState, today: NaiveDate) -> anyhow::Result<usize> {
    let rows: Vec<Due> = sqlx::query_as(DUE_REMINDERS)
        .bind(today)
        .bind(NOTICE_DAYS as i32)
        .fetch_all(&state.db)
        .await?;
    let mut by_recipient: BTreeMap<(String, bool), Vec<Due>> = BTreeMap::new();
    for r in rows {
        by_recipient
            .entry((r.recipient.clone(), r.to_customer))
            .or_default()
            .push(r);
    }
    let mut sent = 0;
    for ((recipient, to_customer), rows) in by_recipient {
        let claimed = claim(state, &rows).await?;
        let Some(first) = claimed.first() else {
            continue;
        };
        let lines: Vec<ReminderLine> = claimed
            .iter()
            .map(|d| ReminderLine {
                number: d.number.clone(),
                customer: d.customer.clone(),
                phone: d.phone.clone(),
                store: d.store.clone(),
                due_date: d.due_date,
                outstanding: d.outstanding,
            })
            .collect();
        let email = if to_customer {
            templates::debt_reminder(&recipient, &first.language, &first.customer, &lines, today)
        } else {
            let link = format!("{}/payments", state.config.app_base_url);
            templates::debts_due(&recipient, &first.language, &lines, today, &link)
        };
        match state.mailer.send(email).await {
            Ok(()) => sent += 1,
            Err(e) => {
                tracing::error!(error = %e, "could not email a debt reminder");
                release(state, &claimed).await?;
            }
        }
    }
    Ok(sent)
}

/// Records the reminders before sending, so two servers never send the same one.
async fn claim(state: &AppState, rows: &[Due]) -> anyhow::Result<Vec<Due>> {
    let mut tx = db::begin(&state.db, &RequestContext::default()).await?;
    let mut claimed = Vec::new();
    for r in rows {
        let new = sqlx::query(
            "INSERT INTO debt_reminders (sale_id, due_date, remind_on, recipient) VALUES ($1, $2, $3, $4)
             ON CONFLICT DO NOTHING",
        )
        .bind(r.sale_id)
        .bind(r.due_date)
        .bind(r.remind_on)
        .bind(&r.recipient)
        .execute(&mut *tx)
        .await?;
        if new.rows_affected() == 1 {
            claimed.push(r.clone());
        }
    }
    tx.commit().await?;
    Ok(claimed)
}

async fn release(state: &AppState, rows: &[Due]) -> anyhow::Result<()> {
    for r in rows {
        sqlx::query(
            "DELETE FROM debt_reminders
              WHERE sale_id = $1 AND due_date = $2 AND remind_on = $3 AND recipient = $4",
        )
        .bind(r.sale_id)
        .bind(r.due_date)
        .bind(r.remind_on)
        .bind(&r.recipient)
        .execute(&state.db)
        .await?;
    }
    Ok(())
}

/// Checks for reminders at start and then every hour. A server that was asleep catches up when it
/// wakes, because the query looks at the latest reminder that has come up, not only today's.
pub async fn reminder_loop(state: AppState) {
    let mut every = tokio::time::interval(std::time::Duration::from_secs(3600));
    loop {
        every.tick().await;
        let now = Utc::now();
        if (now + Duration::hours(2)).hour() < SEND_FROM_HOUR {
            continue;
        }
        match send_reminders(&state, kigali_date(now)).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(messages = n, "debt reminders sent"),
            Err(e) => tracing::error!(error = %e, "debt reminders failed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        s.parse().unwrap()
    }

    fn on(days: i64, amount: &str) -> InstallmentInput {
        InstallmentInput {
            due_date: kigali_date(Utc::now()) + Duration::days(days),
            amount: d(amount),
        }
    }

    fn code(remaining: &str, list: &[InstallmentInput]) -> &'static str {
        match checked(d(remaining), list) {
            Ok(_) => "ok",
            Err(ApiError::Validation { code, .. }) => code,
            Err(_) => "other",
        }
    }

    #[test]
    fn installments_must_cover_exactly_what_remains() {
        assert_eq!(code("0", &[]), "ok");
        assert_eq!(code("100", &[]), "due_date_required");
        assert_eq!(code("100", &[on(0, "100")]), "ok");
        assert_eq!(code("100", &[on(9, "60"), on(2, "40")]), "ok");
        assert_eq!(code("100", &[on(2, "60")]), "installment_sum");
        assert_eq!(code("100", &[on(-1, "100")]), "past_due_date");
        assert_eq!(
            code("100", &[on(2, "50"), on(2, "50")]),
            "duplicate_due_date"
        );
        assert_eq!(code("100", &[on(2, "100"), on(3, "0")]), "invalid_amount");
    }
}
