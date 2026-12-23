//! Reports and dashboards. Every report is one SQL query whose columns follow its column
//! list, so the same definition renders as JSON, XLSX or PDF (`?format=`).

use axum::{
    Json, Router,
    extract::{Query, State},
    http::header,
    response::{IntoResponse, Response},
    routing::get,
};
use chrono::{Datelike, Duration, NaiveDate, Utc};
use rust_decimal::{Decimal, prelude::ToPrimitive};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sqlx::{Row, postgres::PgRow};
use uuid::Uuid;

use crate::{
    AppState,
    auth::{AuthUser, Role},
    error::{ApiError, ApiResult},
    pdf,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/reports/sales", get(sales))
        .route("/reports/profit", get(profit))
        .route("/reports/expenses", get(expenses))
        .route("/reports/payments", get(payments))
        .route("/reports/stock", get(stock))
        .route("/reports/debts", get(debts))
        .route("/reports/purchases", get(purchases))
        .route("/reports/proformas", get(proformas))
        .route("/reports/marketing", get(marketing))
        .route("/reports/business", get(business))
        .route("/dashboard", get(dashboard))
        .route("/nav-counts", get(nav_counts))
}

const STAFF: &[Role] = &[Role::Admin, Role::StoreManager];

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Text,
    Money,
    Qty,
    Int,
}

pub struct Col {
    pub key: &'static str,
    pub en: &'static str,
    pub rw: &'static str,
    pub kind: Kind,
}

const fn col(key: &'static str, en: &'static str, rw: &'static str, kind: Kind) -> Col {
    Col { key, en, rw, kind }
}

pub struct Report {
    pub title_en: &'static str,
    pub title_rw: &'static str,
    pub cols: Vec<Col>,
    /// Cells per row: strings for text and decimals, numbers for counts, null when empty.
    pub rows: Vec<Vec<Value>>,
    /// Human-readable filter lines shown on exports.
    pub filters: Vec<(String, String)>,
}

impl Report {
    fn totals(&self) -> Vec<Value> {
        self.cols
            .iter()
            .enumerate()
            .map(|(i, c)| match c.kind {
                Kind::Money => {
                    let sum: Decimal = self
                        .rows
                        .iter()
                        .filter_map(|r| r[i].as_str()?.parse::<Decimal>().ok())
                        .sum();
                    Value::String(sum.to_string())
                }
                Kind::Int => {
                    Value::from(self.rows.iter().filter_map(|r| r[i].as_i64()).sum::<i64>())
                }
                // Quantities can mix units, so they are not totalled.
                Kind::Text | Kind::Qty => Value::Null,
            })
            .collect()
    }
}

fn read_row(row: &PgRow, cols: &[Col]) -> ApiResult<Vec<Value>> {
    cols.iter()
        .enumerate()
        .map(|(i, c)| {
            Ok(match c.kind {
                Kind::Text => row
                    .try_get::<Option<String>, _>(i)?
                    .map(Value::String)
                    .unwrap_or(Value::Null),
                Kind::Money | Kind::Qty => row
                    .try_get::<Option<Decimal>, _>(i)?
                    .map(|d| Value::String(d.normalize().to_string()))
                    .unwrap_or(Value::Null),
                Kind::Int => row
                    .try_get::<Option<i64>, _>(i)?
                    .map(Value::from)
                    .unwrap_or(Value::Null),
            })
        })
        .collect()
}

// Query parameters -------------------------------------------------------------

#[derive(Deserialize, Default)]
pub struct Params {
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub store_id: Option<Uuid>,
    pub group_by: Option<String>,
    /// json (default), xlsx or pdf.
    pub format: Option<String>,
    /// Export language: en (default) or rw.
    pub lang: Option<String>,
}

fn kigali_today() -> NaiveDate {
    (Utc::now() + Duration::hours(2)).date_naive()
}

/// Defaults to the current month up to today; at most three years.
fn period(p: &Params) -> ApiResult<(NaiveDate, NaiveDate)> {
    let today = kigali_today();
    let to = p.to.unwrap_or(today);
    let from = p
        .from
        .unwrap_or_else(|| to.with_day(1).expect("first of month"));
    if from > to {
        return Err(ApiError::validation(
            "invalid_period",
            "from",
            "the start date is after the end date",
        ));
    }
    if (to - from).num_days() > 3 * 366 {
        return Err(ApiError::validation(
            "period_too_long",
            "from",
            "choose a period of at most three years",
        ));
    }
    Ok((from, to))
}

fn group<'a>(p: &'a Params, allowed: &[&'a str]) -> ApiResult<&'a str> {
    let g = p.group_by.as_deref().unwrap_or(allowed[0]);
    if allowed.contains(&g) {
        Ok(g)
    } else {
        Err(ApiError::validation(
            "invalid_group",
            "group_by",
            format!("one of: {}", allowed.join(", ")),
        ))
    }
}

async fn store_label(state: &AppState, store: Option<Uuid>) -> ApiResult<String> {
    Ok(match store {
        None => "All stores".into(),
        Some(id) => sqlx::query_scalar::<_, String>("SELECT name FROM stores WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| {
                ApiError::validation("store_not_found", "store_id", "store does not exist")
            })?,
    })
}

fn period_filter(from: NaiveDate, to: NaiveDate) -> (String, String) {
    (
        "Period".into(),
        format!("{} – {}", from.format("%d/%m/%Y"), to.format("%d/%m/%Y")),
    )
}

/// One export filter line in the chosen language.
pub fn filter_line(key: &str, value: &str, rw: bool) -> String {
    if !rw {
        return format!("{key}: {value}");
    }
    let key = match key {
        "Period" => "Igihe",
        "Store" => "Iduka",
        "Date" => "Itariki",
        "Note" => "Icyitonderwa",
        other => other,
    };
    let value = match value {
        "All stores" => "Amaduka yose",
        "Proformas counted by issue date; revenue by sale date" => {
            "Proforma zibarwa ku itariki zatangiweho; amafaranga ku itariki y'igurisha"
        }
        other => other,
    };
    format!("{key}: {value}")
}

// Output -------------------------------------------------------------------------

async fn respond(report: Report, p: &Params) -> ApiResult<Response> {
    let rw = match p.lang.as_deref() {
        None | Some("en") => false,
        Some("rw") => true,
        Some(_) => {
            return Err(ApiError::validation(
                "invalid_language",
                "lang",
                "language must be en or rw",
            ));
        }
    };
    match p.format.as_deref().unwrap_or("json") {
        "json" => Ok(Json(to_json(&report)).into_response()),
        "xlsx" => {
            let bytes = to_xlsx(&report, rw)?;
            Ok(file(
                bytes,
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                &report,
                "xlsx",
            ))
        }
        "pdf" => {
            let bytes = pdf::report(&report, rw, &report.totals()).await?;
            Ok(file(bytes, "application/pdf", &report, "pdf"))
        }
        _ => Err(ApiError::validation(
            "invalid_format",
            "format",
            "format must be json, xlsx or pdf",
        )),
    }
}

fn file(bytes: Vec<u8>, ctype: &str, r: &Report, ext: &str) -> Response {
    let name = format!(
        "{}-{}.{ext}",
        r.title_en.to_lowercase().replace(' ', "-"),
        kigali_today()
    );
    (
        [
            (header::CONTENT_TYPE, ctype.to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        bytes,
    )
        .into_response()
}

#[derive(Serialize)]
struct ColumnDto {
    key: &'static str,
    label_en: &'static str,
    label_rw: &'static str,
    kind: &'static str,
}

fn to_json(r: &Report) -> Value {
    let keyed = |cells: &[Value]| {
        let mut m = Map::new();
        for (c, v) in r.cols.iter().zip(cells) {
            m.insert(c.key.into(), v.clone());
        }
        Value::Object(m)
    };
    let columns: Vec<ColumnDto> = r
        .cols
        .iter()
        .map(|c| ColumnDto {
            key: c.key,
            label_en: c.en,
            label_rw: c.rw,
            kind: match c.kind {
                Kind::Text => "text",
                Kind::Money => "money",
                Kind::Qty => "qty",
                Kind::Int => "int",
            },
        })
        .collect();
    json!({
        "title": r.title_en,
        "columns": columns,
        "rows": r.rows.iter().map(|row| keyed(row)).collect::<Vec<_>>(),
        "totals": keyed(&r.totals()),
    })
}

fn to_xlsx(r: &Report, rw: bool) -> ApiResult<Vec<u8>> {
    use rust_xlsxwriter::{Format, Workbook};
    let inner = || -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
        let mut wb = Workbook::new();
        let ws = wb.add_worksheet();
        let bold = Format::new().set_bold();
        let money = Format::new().set_num_format("#,##0.00");
        let money_bold = Format::new().set_num_format("#,##0.00").set_bold();
        let qty = Format::new().set_num_format("#,##0.###");
        ws.write_string_with_format(
            0,
            0,
            format!(
                "{} — {}",
                pdf::COMPANY_NAME,
                if rw { r.title_rw } else { r.title_en }
            ),
            &bold,
        )?;
        let mut row = 1u32;
        for (k, v) in &r.filters {
            ws.write_string(row, 0, filter_line(k, v, rw))?;
            row += 1;
        }
        row += 1;
        for (i, c) in r.cols.iter().enumerate() {
            ws.write_string_with_format(row, i as u16, if rw { c.rw } else { c.en }, &bold)?;
            ws.set_column_width(i as u16, if c.kind == Kind::Text { 28 } else { 16 })?;
        }
        let write =
            |ws: &mut rust_xlsxwriter::Worksheet, row: u32, cells: &[Value], total: bool| {
                for (i, (c, v)) in r.cols.iter().zip(cells).enumerate() {
                    let col = i as u16;
                    match (c.kind, v) {
                        (_, Value::Null) => {}
                        (Kind::Text, v) => {
                            ws.write_string(row, col, v.as_str().unwrap_or_default())?;
                        }
                        (Kind::Int, v) => {
                            ws.write_number(row, col, v.as_f64().unwrap_or_default())?;
                        }
                        (kind, v) => {
                            let n = v
                                .as_str()
                                .and_then(|s| s.parse::<Decimal>().ok())
                                .and_then(|d| d.to_f64())
                                .unwrap_or_default();
                            let f = match (kind, total) {
                                (Kind::Money, true) => &money_bold,
                                (Kind::Money, false) => &money,
                                _ => &qty,
                            };
                            ws.write_number_with_format(row, col, n, f)?;
                        }
                    }
                }
                Ok::<_, rust_xlsxwriter::XlsxError>(())
            };
        for cells in &r.rows {
            row += 1;
            write(ws, row, cells, false)?;
        }
        row += 1;
        write(ws, row, &r.totals(), true)?;
        ws.write_string_with_format(row, 0, if rw { "Igiteranyo" } else { "Total" }, &bold)?;
        wb.save_to_buffer()
    };
    inner().map_err(|e| ApiError::Internal(anyhow::anyhow!("xlsx export failed: {e}")))
}

// Reports --------------------------------------------------------------------------

async fn run(
    state: &AppState,
    sql: &str,
    cols: &[Col],
    bind: impl FnOnce(SqlArgs) -> SqlArgs,
) -> ApiResult<Vec<Vec<Value>>> {
    let args = bind(SqlArgs::default());
    let mut q = sqlx::query(sqlx::AssertSqlSafe(sql.to_string()));
    for a in args.0 {
        q = match a {
            Arg::Date(d) => q.bind(d),
            Arg::Uuid(u) => q.bind(u),
        };
    }
    q.fetch_all(&state.db)
        .await?
        .iter()
        .map(|r| read_row(r, cols))
        .collect()
}

enum Arg {
    Date(NaiveDate),
    Uuid(Option<Uuid>),
}

#[derive(Default)]
struct SqlArgs(Vec<Arg>);

impl SqlArgs {
    fn date(mut self, d: NaiveDate) -> Self {
        self.0.push(Arg::Date(d));
        self
    }
    fn uuid(mut self, u: Option<Uuid>) -> Self {
        self.0.push(Arg::Uuid(u));
        self
    }
}

/// Posted sales in the period; managers see their own store.
async fn sales(
    State(state): State<AppState>,
    user: AuthUser,
    Query(p): Query<Params>,
) -> ApiResult<Response> {
    user.require(STAFF)?;
    let store = user.store_filter(p.store_id)?;
    let (from, to) = period(&p)?;
    let g = group(&p, &["day", "product", "store", "customer", "seller"])?;
    let base = "FROM sales s WHERE s.status = 'POSTED'
                  AND (s.posted_at AT TIME ZONE 'Africa/Kigali')::date BETWEEN $1 AND $2
                  AND ($3::uuid IS NULL OR s.store_id = $3)";
    let cols_money = || {
        vec![
            col("invoices", "Invoices", "Fagitire", Kind::Int),
            col(
                "gross",
                "Gross sales",
                "Igurisha mbere y'igabanyirizwa",
                Kind::Money,
            ),
            col("discount", "Discounts", "Igabanyirizwa", Kind::Money),
            col("net", "Net sales", "Igurisha nyaryo", Kind::Money),
        ]
    };
    let (sql, mut cols) = match g {
        "product" => (
            format!(
                "SELECT p.name_en, count(DISTINCT s.id), sum(si.qty), sum(si.line_total + si.discount_amount),
                        sum(si.discount_amount), sum(si.line_total)
                   FROM sale_items si JOIN products p ON p.id = si.product_id
                   JOIN LATERAL (SELECT s.* {base} AND s.id = si.sale_id) s ON true
                  GROUP BY p.id ORDER BY sum(si.line_total) DESC"
            ),
            vec![
                col("product", "Product", "Igicuruzwa", Kind::Text),
                col("invoices", "Invoices", "Fagitire", Kind::Int),
                col("qty", "Quantity", "Ingano", Kind::Qty),
                col("gross", "Gross sales", "Igurisha mbere y'igabanyirizwa", Kind::Money),
                col("discount", "Discounts", "Igabanyirizwa", Kind::Money),
                col("net", "Net sales", "Igurisha nyaryo", Kind::Money),
            ],
        ),
        _ => {
            let (key, join, label) = match g {
                "day" => ("to_char((s.posted_at AT TIME ZONE 'Africa/Kigali')::date, 'YYYY-MM-DD')", "", col("day", "Date", "Itariki", Kind::Text)),
                "store" => ("st.name", "JOIN stores st ON st.id = s.store_id", col("store", "Store", "Iduka", Kind::Text)),
                "customer" => (
                    "coalesce(c.company_name || ' — ', '') || c.full_name",
                    "JOIN customers c ON c.id = s.customer_id",
                    col("customer", "Customer", "Umukiriya", Kind::Text),
                ),
                _ => ("u.full_name", "JOIN users u ON u.id = s.sold_by", col("seller", "Sold by", "Yagurishijwe na", Kind::Text)),
            };
            let base = base.replacen("FROM sales s", &format!("FROM sales s {join}"), 1);
            (
                format!(
                    "SELECT {key}, count(*), sum(s.subtotal), sum(s.discount_amount), sum(s.total) {base}
                      GROUP BY 1 ORDER BY {}",
                    if g == "day" { "1" } else { "5 DESC" }
                ),
                std::iter::once(label).chain(cols_money()).collect(),
            )
        }
    };
    cols.shrink_to_fit();
    let rows = run(&state, &sql, &cols, |a| a.date(from).date(to).uuid(store)).await?;
    let report = Report {
        title_en: "Sales report",
        title_rw: "Raporo y'igurisha",
        cols,
        rows,
        filters: vec![
            period_filter(from, to),
            ("Store".into(), store_label(&state, store).await?),
        ],
    };
    respond(report, &p).await
}

/// Gross profit (revenue − batch cost) and net profit (− expenses). Admin only: it shows cost.
async fn profit(
    State(state): State<AppState>,
    user: AuthUser,
    Query(p): Query<Params>,
) -> ApiResult<Response> {
    user.require(&[Role::Admin])?;
    let (from, to) = period(&p)?;
    let store = p.store_id;
    let g = group(&p, &["store", "day", "product"])?;
    let money = |k, en, rw| col(k, en, rw, Kind::Money);
    let (sql, cols) = match g {
        "product" => (
            "SELECT p.name_en, sum(bp.qty), sum(bp.revenue), sum(bp.cost), sum(bp.profit)
               FROM batch_profit bp JOIN products p ON p.id = bp.product_id
              WHERE bp.day BETWEEN $1 AND $2 AND ($3::uuid IS NULL OR bp.store_id = $3)
              GROUP BY p.id ORDER BY sum(bp.profit) DESC"
                .to_string(),
            vec![
                col("product", "Product", "Igicuruzwa", Kind::Text),
                col("qty", "Quantity", "Ingano", Kind::Qty),
                money("revenue", "Revenue", "Amafaranga yinjiye"),
                money("cost", "Cost of goods", "Igiciro cy'ibicuruzwa"),
                money("gross_profit", "Gross profit", "Inyungu mbumbe"),
            ],
        ),
        _ => {
            let (key, join, label) = if g == "store" {
                (
                    "st.name",
                    "JOIN stores st ON st.id = np.store_id",
                    col("store", "Store", "Iduka", Kind::Text),
                )
            } else {
                (
                    "to_char(np.day, 'YYYY-MM-DD')",
                    "",
                    col("day", "Date", "Itariki", Kind::Text),
                )
            };
            (
                format!(
                    "SELECT {key}, sum(np.revenue), sum(np.cost), sum(np.gross_profit), sum(np.expenses), sum(np.net_profit)
                       FROM net_profit np {join}
                      WHERE np.day BETWEEN $1 AND $2 AND ($3::uuid IS NULL OR np.store_id = $3)
                      GROUP BY 1 ORDER BY 1"
                ),
                vec![
                    label,
                    money("revenue", "Revenue", "Amafaranga yinjiye"),
                    money("cost", "Cost of goods", "Igiciro cy'ibicuruzwa"),
                    money("gross_profit", "Gross profit", "Inyungu mbumbe"),
                    money("expenses", "Expenses", "Amafaranga yakoreshejwe"),
                    money("net_profit", "Net profit", "Inyungu nyayo"),
                ],
            )
        }
    };
    let rows = run(&state, &sql, &cols, |a| a.date(from).date(to).uuid(store)).await?;
    let report = Report {
        title_en: "Profit report",
        title_rw: "Raporo y'inyungu",
        cols,
        rows,
        filters: vec![
            period_filter(from, to),
            ("Store".into(), store_label(&state, store).await?),
        ],
    };
    respond(report, &p).await
}

fn day_col() -> Col {
    col("day", "Date", "Itariki", Kind::Text)
}

fn store_col() -> Col {
    col("store", "Store", "Iduka", Kind::Text)
}

fn customer_col() -> Col {
    col("customer", "Customer", "Umukiriya", Kind::Text)
}

/// Days read in date order; other groups put the largest amount (column `amount`) first.
fn order(group: &str, amount: usize) -> String {
    if group == "day" {
        "1".into()
    } else {
        format!("{amount} DESC, 1")
    }
}

/// Posted expenses.
async fn expenses(
    State(state): State<AppState>,
    user: AuthUser,
    Query(p): Query<Params>,
) -> ApiResult<Response> {
    user.require(STAFF)?;
    let store = user.store_filter(p.store_id)?;
    let (from, to) = period(&p)?;
    let g = group(&p, &["category", "day", "store"])?;
    let (key, label) = match g {
        "day" => ("to_char(e.expense_date, 'YYYY-MM-DD')", day_col()),
        "store" => ("st.name", store_col()),
        _ => (
            "c.name_en",
            col("category", "Category", "Icyiciro", Kind::Text),
        ),
    };
    let cols = vec![
        label,
        col("count", "Entries", "Umubare", Kind::Int),
        col("amount", "Amount", "Amafaranga", Kind::Money),
    ];
    let sql = format!(
        "SELECT {key}, count(*), sum(e.amount)
           FROM expenses e JOIN expense_categories c ON c.id = e.category_id JOIN stores st ON st.id = e.store_id
          WHERE e.status = 'POSTED' AND e.expense_date BETWEEN $1 AND $2 AND ($3::uuid IS NULL OR e.store_id = $3)
          GROUP BY 1 ORDER BY {}",
        order(g, 3)
    );
    let rows = run(&state, &sql, &cols, |a| a.date(from).date(to).uuid(store)).await?;
    let report = Report {
        title_en: "Expenses report",
        title_rw: "Raporo y'amafaranga yakoreshejwe",
        cols,
        rows,
        filters: vec![
            period_filter(from, to),
            ("Store".into(), store_label(&state, store).await?),
        ],
    };
    respond(report, &p).await
}

/// Posted payments received.
async fn payments(
    State(state): State<AppState>,
    user: AuthUser,
    Query(p): Query<Params>,
) -> ApiResult<Response> {
    user.require(STAFF)?;
    let store = user.store_filter(p.store_id)?;
    let (from, to) = period(&p)?;
    let g = group(&p, &["method", "day", "store", "customer"])?;
    let (key, label) = match g {
        "day" => (
            "to_char((pa.paid_at AT TIME ZONE 'Africa/Kigali')::date, 'YYYY-MM-DD')",
            day_col(),
        ),
        "store" => ("st.name", store_col()),
        "customer" => (
            "coalesce(c.company_name || ' — ', '') || c.full_name",
            customer_col(),
        ),
        _ => (
            "pa.method::text",
            col("method", "Method", "Uburyo", Kind::Text),
        ),
    };
    let cols = vec![
        label,
        col("count", "Payments", "Ubwishyu", Kind::Int),
        col("amount", "Amount", "Amafaranga", Kind::Money),
    ];
    let sql = format!(
        "SELECT {key}, count(*), sum(pa.amount)
           FROM payments pa JOIN stores st ON st.id = pa.store_id JOIN customers c ON c.id = pa.customer_id
          WHERE pa.status = 'POSTED' AND (pa.paid_at AT TIME ZONE 'Africa/Kigali')::date BETWEEN $1 AND $2
            AND ($3::uuid IS NULL OR pa.store_id = $3)
          GROUP BY 1 ORDER BY {}",
        order(g, 3)
    );
    let rows = run(&state, &sql, &cols, |a| a.date(from).date(to).uuid(store)).await?;
    let report = Report {
        title_en: "Payments report",
        title_rw: "Raporo y'ubwishyu",
        cols,
        rows,
        filters: vec![
            period_filter(from, to),
            ("Store".into(), store_label(&state, store).await?),
        ],
    };
    respond(report, &p).await
}

/// Quantities that entered and left per day and product. Transfers count only when one store is
/// chosen, because across all stores nothing enters or leaves with them.
async fn stock_by_day(state: &AppState, store: Option<Uuid>, p: &Params) -> ApiResult<Response> {
    let (from, to) = period(p)?;
    let cols = vec![
        day_col(),
        col("product", "Product", "Igicuruzwa", Kind::Text),
        col("unit", "Unit", "Igipimo", Kind::Text),
        col("qty_in", "In", "Ibyinjiye", Kind::Qty),
        col("qty_out", "Out", "Ibyasohotse", Kind::Qty),
    ];
    let rows = run(
        state,
        "SELECT to_char((m.created_at AT TIME ZONE 'Africa/Kigali')::date, 'YYYY-MM-DD'), p.name_en, p.unit,
                sum(m.qty_change) FILTER (WHERE m.qty_change > 0),
                -sum(m.qty_change) FILTER (WHERE m.qty_change < 0)
           FROM stock_movements m JOIN batches b ON b.id = m.batch_id JOIN products p ON p.id = b.product_id
          WHERE (m.created_at AT TIME ZONE 'Africa/Kigali')::date BETWEEN $1 AND $2
            AND (m.store_id = $3 OR ($3::uuid IS NULL AND m.ref_type::text <> 'TRANSFER'))
          GROUP BY 1, p.id ORDER BY 1, lower(p.name_en)",
        &cols,
        |a| a.date(from).date(to).uuid(store),
    )
    .await?;
    let report = Report {
        title_en: "Daily stock movement",
        title_rw: "Ibyinjiye n'ibyasohotse mu bubiko ku munsi",
        cols,
        rows,
        filters: vec![
            period_filter(from, to),
            ("Store".into(), store_label(state, store).await?),
        ],
    };
    respond(report, p).await
}

/// Stock on hand per product, or movement per day. The cost value column is admin only.
async fn stock(
    State(state): State<AppState>,
    user: AuthUser,
    Query(p): Query<Params>,
) -> ApiResult<Response> {
    user.require(STAFF)?;
    let store = user.store_filter(p.store_id)?;
    if group(&p, &["product", "day"])? == "day" {
        return stock_by_day(&state, store, &p).await;
    }
    let mut cols = vec![
        col("product", "Product", "Igicuruzwa", Kind::Text),
        col("unit", "Unit", "Igipimo", Kind::Text),
        col("quantity", "On hand", "Ibihari", Kind::Qty),
        col("min_stock", "Minimum", "Umubare muto ukenewe", Kind::Qty),
        col("status", "Status", "Uko bihagaze", Kind::Text),
    ];
    if user.is_admin() {
        cols.push(col(
            "cost_value",
            "Cost value",
            "Agaciro ku giciro cyaguzwe",
            Kind::Money,
        ));
    }
    let rows = run(
        &state,
        "SELECT p.name_en, p.unit, coalesce(sum(ss.quantity), 0),
                CASE WHEN p.min_stock > 0 THEN p.min_stock END,
                CASE WHEN coalesce(sum(ss.quantity), 0) = 0 THEN 'OUT'
                     WHEN coalesce(sum(ss.quantity), 0) < p.min_stock THEN 'LOW' ELSE 'OK' END,
                coalesce(sum(round(ss.quantity * b.landed_unit_cost, 2)), 0)
           FROM products p
           LEFT JOIN batches b ON b.product_id = p.id
           LEFT JOIN store_stock ss ON ss.batch_id = b.id AND ($1::uuid IS NULL OR ss.store_id = $1)
                AND ss.store_id IN (SELECT id FROM stores WHERE is_active)
          WHERE p.is_active
          GROUP BY p.id ORDER BY lower(p.name_en)",
        &cols,
        |a| a.uuid(store),
    )
    .await?;
    let report = Report {
        title_en: "Stock report",
        title_rw: "Raporo y'ububiko",
        cols,
        rows,
        filters: vec![
            ("Date".into(), kigali_today().format("%d/%m/%Y").to_string()),
            ("Store".into(), store_label(&state, store).await?),
        ],
    };
    respond(report, &p).await
}

/// What is owed now, by payment date or by store.
async fn debts_by(state: &AppState, g: &str, p: &Params) -> ApiResult<Response> {
    let (key, label) = if g == "day" {
        (
            "to_char(o.due_date, 'YYYY-MM-DD')",
            col("day", "Payment date", "Itariki yo kwishyura", Kind::Text),
        )
    } else {
        ("st.name", store_col())
    };
    let cols = vec![
        label,
        col(
            "open_invoices",
            "Open invoices",
            "Fagitire zitishyuwe",
            Kind::Int,
        ),
        col("overdue", "Overdue", "Ibyarengeje itariki", Kind::Money),
        col(
            "total",
            "Total due",
            "Igiteranyo kigomba kwishyurwa",
            Kind::Money,
        ),
    ];
    let sql = format!(
        "SELECT {key}, count(DISTINCT o.sale_id),
                sum(o.outstanding) FILTER (WHERE o.due_date < (now() AT TIME ZONE 'Africa/Kigali')::date),
                sum(o.outstanding)
           FROM open_installments o JOIN sales s ON s.id = o.sale_id JOIN stores st ON st.id = s.store_id
          WHERE o.outstanding > 0
          GROUP BY 1 ORDER BY {}",
        order(g, 4)
    );
    let rows = run(state, &sql, &cols, |a| a).await?;
    let report = Report {
        title_en: "Customer debts",
        title_rw: "Imyenda y'abakiriya",
        cols,
        rows,
        filters: vec![("Date".into(), kigali_today().format("%d/%m/%Y").to_string())],
    };
    respond(report, p).await
}

/// Customer debts, by default per customer with the age of the open invoices. Every manager sees
/// all stores.
async fn debts(
    State(state): State<AppState>,
    user: AuthUser,
    Query(p): Query<Params>,
) -> ApiResult<Response> {
    user.require(STAFF)?;
    let g = group(&p, &["customer", "day", "store"])?;
    if g != "customer" {
        return debts_by(&state, g, &p).await;
    }
    let m = |k, en, rw| col(k, en, rw, Kind::Money);
    let cols = vec![
        col("customer", "Customer", "Umukiriya", Kind::Text),
        col("phone", "Phone", "Telefone", Kind::Text),
        col(
            "open_invoices",
            "Open invoices",
            "Fagitire zitishyuwe",
            Kind::Int,
        ),
        m("days_0_30", "0–30 days", "Iminsi 0–30"),
        m("days_31_60", "31–60 days", "Iminsi 31–60"),
        m("days_61_90", "61–90 days", "Iminsi 61–90"),
        m("days_90_plus", "Over 90 days", "Hejuru y'iminsi 90"),
        m("total", "Total due", "Igiteranyo kigomba kwishyurwa"),
    ];
    let rows = run(
        &state,
        "WITH o AS (
             SELECT customer_id, balance,
                    (now() AT TIME ZONE 'Africa/Kigali')::date - (posted_at AT TIME ZONE 'Africa/Kigali')::date AS age
               FROM invoice_balances WHERE balance > 0)
         SELECT coalesce(c.company_name || ' — ', '') || c.full_name, c.phone, count(*),
                sum(balance) FILTER (WHERE age <= 30), sum(balance) FILTER (WHERE age BETWEEN 31 AND 60),
                sum(balance) FILTER (WHERE age BETWEEN 61 AND 90), sum(balance) FILTER (WHERE age > 90),
                sum(balance)
           FROM o JOIN customers c ON c.id = o.customer_id
          GROUP BY c.id ORDER BY sum(balance) DESC",
        &cols,
        |a| a,
    )
    .await?;
    let report = Report {
        title_en: "Customer debts",
        title_rw: "Imyenda y'abakiriya",
        cols,
        rows,
        filters: vec![("Date".into(), kigali_today().format("%d/%m/%Y").to_string())],
    };
    respond(report, &p).await
}

// Dashboard -------------------------------------------------------------------------

#[derive(Serialize)]
pub struct Dashboard {
    pub role: Role,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub store_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sales_today: Option<Decimal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invoices_today: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sales_month: Option<Decimal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payments_month: Option<Decimal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expenses_month: Option<Decimal>,
    /// Admin only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gross_profit_month: Option<Decimal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub net_profit_month: Option<Decimal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub customer_debt: Option<Decimal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub low_stock_products: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft_sales: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending_discounts: Option<i64>,
    /// Marketer: own proformas this month by status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proformas_month: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proformas_open: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proformas_converted_month: Option<i64>,
    /// Customer: own debt and open invoices.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open_invoices: Option<i64>,
}

impl Dashboard {
    fn empty(role: Role) -> Self {
        Self {
            role,
            store_id: None,
            sales_today: None,
            invoices_today: None,
            sales_month: None,
            payments_month: None,
            expenses_month: None,
            gross_profit_month: None,
            net_profit_month: None,
            customer_debt: None,
            low_stock_products: None,
            draft_sales: None,
            pending_discounts: None,
            proformas_month: None,
            proformas_open: None,
            proformas_converted_month: None,
            open_invoices: None,
        }
    }
}

async fn low_stock_count(db: &sqlx::PgPool, store: Option<Uuid>) -> ApiResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM (
             SELECT p.id FROM products p
               LEFT JOIN batches b ON b.product_id = p.id
               LEFT JOIN store_stock ss ON ss.batch_id = b.id AND ($1::uuid IS NULL OR ss.store_id = $1)
              WHERE p.is_active AND p.min_stock > 0
              GROUP BY p.id HAVING coalesce(sum(ss.quantity), 0) < min(p.min_stock)) x",
    )
    .bind(store)
    .fetch_one(db)
    .await?)
}

async fn draft_sale_count(db: &sqlx::PgPool, store: Option<Uuid>) -> ApiResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM sales WHERE status = 'DRAFT' AND ($1::uuid IS NULL OR store_id = $1)",
    )
    .bind(store)
    .fetch_one(db)
    .await?)
}

async fn pending_discount_count(db: &sqlx::PgPool, store: Option<Uuid>) -> ApiResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM discount_requests dr JOIN sales s ON s.id = dr.sale_id
          WHERE dr.status = 'PENDING' AND ($1::uuid IS NULL OR s.store_id = $1)",
    )
    .bind(store)
    .fetch_one(db)
    .await?)
}

/// Things waiting for the signed-in user, keyed by app route, for menu badges.
/// Only non-zero counts are included.
async fn nav_counts(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<std::collections::BTreeMap<&'static str, i64>>> {
    let db = &state.db;
    let mut out = std::collections::BTreeMap::new();
    match user.role {
        Role::Admin | Role::StoreManager => {
            let store = user.store_filter(None)?;
            out.insert("sales", draft_sale_count(db, store).await?);
            out.insert("stock", low_stock_count(db, store).await?);
            out.insert("payments", crate::debts::due_count(db, store).await?);
            if user.is_admin() {
                out.insert("discounts", pending_discount_count(db, None).await?);
            }
        }
        Role::Marketer | Role::Customer => {}
    }
    if matches!(user.role, Role::Admin | Role::Marketer) {
        out.insert(
            "quote-requests",
            sqlx::query_scalar("SELECT count(*) FROM quote_requests WHERE status = 'NEW'")
                .fetch_one(db)
                .await?,
        );
    }
    if user.role == Role::Customer {
        out.insert(
            "invoices",
            sqlx::query_scalar(
                "SELECT count(*) FROM customers c JOIN invoice_balances ib ON ib.customer_id = c.id
                  WHERE c.user_id = $1 AND ib.balance > 0",
            )
            .bind(user.id)
            .fetch_one(db)
            .await?,
        );
    }
    out.retain(|_, n| *n > 0);
    Ok(Json(out))
}

async fn dashboard(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Dashboard>> {
    let today = kigali_today();
    let month = today.with_day(1).expect("first of month");
    let db = &state.db;
    let mut d = Dashboard::empty(user.role);
    match user.role {
        Role::Admin | Role::StoreManager => {
            let store = user.store_filter(None)?;
            d.store_id = store;
            let (today_total, today_count, month_total): (Decimal, i64, Decimal) = sqlx::query_as(
                "SELECT coalesce(sum(total) FILTER (WHERE day = $1), 0), count(*) FILTER (WHERE day = $1),
                        coalesce(sum(total), 0)
                   FROM (SELECT total, (posted_at AT TIME ZONE 'Africa/Kigali')::date AS day FROM sales
                          WHERE status = 'POSTED' AND ($3::uuid IS NULL OR store_id = $3)) s
                  WHERE day BETWEEN $2 AND $1",
            )
            .bind(today)
            .bind(month)
            .bind(store)
            .fetch_one(db)
            .await?;
            d.sales_today = Some(today_total);
            d.invoices_today = Some(today_count);
            d.sales_month = Some(month_total);
            d.payments_month = Some(
                sqlx::query_scalar(
                    "SELECT coalesce(sum(amount), 0) FROM payments WHERE status = 'POSTED'
                        AND (paid_at AT TIME ZONE 'Africa/Kigali')::date BETWEEN $1 AND $2
                        AND ($3::uuid IS NULL OR store_id = $3)",
                )
                .bind(month)
                .bind(today)
                .bind(store)
                .fetch_one(db)
                .await?,
            );
            let expenses: Decimal = sqlx::query_scalar(
                "SELECT coalesce(sum(amount), 0) FROM expenses WHERE status = 'POSTED'
                    AND expense_date BETWEEN $1 AND $2 AND ($3::uuid IS NULL OR store_id = $3)",
            )
            .bind(month)
            .bind(today)
            .bind(store)
            .fetch_one(db)
            .await?;
            d.expenses_month = Some(expenses);
            if user.is_admin() {
                let gross: Decimal = sqlx::query_scalar(
                    "SELECT coalesce(sum(profit), 0) FROM batch_profit WHERE day BETWEEN $1 AND $2",
                )
                .bind(month)
                .bind(today)
                .fetch_one(db)
                .await?;
                d.gross_profit_month = Some(gross);
                d.net_profit_month = Some(gross - expenses);
            }
            d.customer_debt = Some(
                sqlx::query_scalar("SELECT coalesce(sum(debt), 0) FROM customer_debts")
                    .fetch_one(db)
                    .await?,
            );
            d.low_stock_products = Some(low_stock_count(db, store).await?);
            d.draft_sales = Some(draft_sale_count(db, store).await?);
            d.pending_discounts = Some(pending_discount_count(db, store).await?);
        }
        Role::Marketer => {
            let (month_count, open, converted): (i64, i64, i64) = sqlx::query_as(
                "SELECT count(*) FILTER (WHERE (p.issued_at AT TIME ZONE 'Africa/Kigali')::date >= $2),
                        count(*) FILTER (WHERE ps.status IN ('PENDING', 'PARTIALLY_CONVERTED')),
                        count(*) FILTER (WHERE ps.status = 'CONVERTED' AND (p.issued_at AT TIME ZONE 'Africa/Kigali')::date >= $2)
                   FROM proformas p JOIN proforma_status ps ON ps.proforma_id = p.id
                  WHERE p.issued_by = $1",
            )
            .bind(user.id)
            .bind(month)
            .fetch_one(db)
            .await?;
            d.proformas_month = Some(month_count);
            d.proformas_open = Some(open);
            d.proformas_converted_month = Some(converted);
        }
        Role::Customer => {
            let (debt, open): (Decimal, i64) = sqlx::query_as(
                "SELECT coalesce(sum(ib.balance), 0), count(*) FILTER (WHERE ib.balance > 0)
                   FROM customers c LEFT JOIN invoice_balances ib ON ib.customer_id = c.id
                  WHERE c.user_id = $1",
            )
            .bind(user.id)
            .fetch_one(db)
            .await?;
            d.customer_debt = Some(debt);
            d.open_invoices = Some(open);
        }
    }
    Ok(Json(d))
}

/// Posted purchases by purchase date, with total landed cost. Admin only: it shows cost.
async fn purchases(
    State(state): State<AppState>,
    user: AuthUser,
    Query(p): Query<Params>,
) -> ApiResult<Response> {
    user.require(&[Role::Admin])?;
    let (from, to) = period(&p)?;
    let g = group(&p, &["supplier", "product", "day"])?;
    let (key, label) = match g {
        "product" => (
            "pr.name_en",
            col("product", "Product", "Igicuruzwa", Kind::Text),
        ),
        "day" => (
            "to_char(pu.purchase_date, 'YYYY-MM-DD')",
            col("day", "Date", "Itariki", Kind::Text),
        ),
        _ => (
            "su.company_name",
            col("supplier", "Supplier", "Utanga ibicuruzwa", Kind::Text),
        ),
    };
    let cols = vec![
        label,
        col("purchases", "Purchases", "Ibyaguzwe", Kind::Int),
        col("lines", "Product lines", "Imirongo", Kind::Int),
        col("qty", "Quantity", "Ingano", Kind::Qty),
        col("cost", "Landed cost", "Igiciro cyose", Kind::Money),
    ];
    let sql = format!(
        "SELECT {key}, count(DISTINCT pu.id), count(b.id), sum(b.qty_received),
                sum(round(b.qty_received * b.landed_unit_cost, 2))
           FROM purchases pu
           JOIN batches b ON b.purchase_id = pu.id
           JOIN suppliers su ON su.id = pu.supplier_id
           JOIN products pr ON pr.id = b.product_id
          WHERE pu.status = 'POSTED' AND pu.purchase_date BETWEEN $1 AND $2
          GROUP BY 1 ORDER BY {}",
        if g == "day" { "1" } else { "5 DESC" }
    );
    let rows = run(&state, &sql, &cols, |a| a.date(from).date(to)).await?;
    let report = Report {
        title_en: "Purchases report",
        title_rw: "Raporo y'ibyaguzwe",
        cols,
        rows,
        filters: vec![period_filter(from, to)],
    };
    respond(report, &p).await
}

/// Proformas issued in the period, with their current status. Admin only.
async fn proformas(
    State(state): State<AppState>,
    user: AuthUser,
    Query(p): Query<Params>,
) -> ApiResult<Response> {
    user.require(&[Role::Admin])?;
    let (from, to) = period(&p)?;
    let g = group(&p, &["issuer", "day", "status", "customer"])?;
    let (key, join, label) = match g {
        "day" => (
            "to_char((pr.issued_at AT TIME ZONE 'Africa/Kigali')::date, 'YYYY-MM-DD')",
            "",
            day_col(),
        ),
        "status" => (
            "initcap(replace(ps.status, '_', ' '))",
            "",
            col("status", "Status", "Uko bihagaze", Kind::Text),
        ),
        "customer" => (
            "coalesce(c.company_name || ' — ', '') || c.full_name",
            "JOIN customers c ON c.id = pr.customer_id",
            col("customer", "Customer", "Umukiriya", Kind::Text),
        ),
        _ => (
            "u.full_name",
            "JOIN users u ON u.id = pr.issued_by",
            col("issuer", "Issued by", "Yatanzwe na", Kind::Text),
        ),
    };
    let cols = vec![
        label,
        col("proformas", "Proformas", "Proforma", Kind::Int),
        col("amount", "Quoted amount", "Amafaranga yasabwe", Kind::Money),
    ];
    let sql = format!(
        "SELECT {key}, count(*), sum(t.total)
           FROM proformas pr
           JOIN proforma_status ps ON ps.proforma_id = pr.id
           JOIN (SELECT proforma_id, sum(line_total) AS total FROM proforma_items GROUP BY 1) t
             ON t.proforma_id = pr.id
           {join}
          WHERE (pr.issued_at AT TIME ZONE 'Africa/Kigali')::date BETWEEN $1 AND $2
          GROUP BY 1 ORDER BY {}",
        order(g, 3)
    );
    let rows = run(&state, &sql, &cols, |a| a.date(from).date(to)).await?;
    let report = Report {
        title_en: "Proformas report",
        title_rw: "Raporo ya proforma",
        cols,
        rows,
        filters: vec![period_filter(from, to)],
    };
    respond(report, &p).await
}

/// Per person or day: proformas issued in the period and how many led to sales (by issue date),
/// plus revenue from sale lines linked to proformas, posted in the period (by sale date).
async fn marketing(
    State(state): State<AppState>,
    user: AuthUser,
    Query(p): Query<Params>,
) -> ApiResult<Response> {
    user.require(&[Role::Admin])?;
    let (from, to) = period(&p)?;
    let g = group(&p, &["issuer", "day"])?;
    let (issue_key, sale_key, name, join, label) = if g == "day" {
        (
            "to_char((pr.issued_at AT TIME ZONE 'Africa/Kigali')::date, 'YYYY-MM-DD')",
            "to_char((s.posted_at AT TIME ZONE 'Africa/Kigali')::date, 'YYYY-MM-DD')",
            "coalesce(q.k, r.k)",
            "",
            day_col(),
        )
    } else {
        (
            "pr.issued_by",
            "pr.issued_by",
            "u.full_name",
            "JOIN users u ON u.id = coalesce(q.k, r.k)",
            col("issuer", "Issued by", "Yatanzwe na", Kind::Text),
        )
    };
    let cols = vec![
        label,
        col("issued", "Proformas issued", "Proforma zatanzwe", Kind::Int),
        col("any_converted", "With a sale", "Zaguzwe", Kind::Int),
        col("fully_converted", "Fully sold", "Zaguzwe zose", Kind::Int),
        col("conversion_pct", "Conversion %", "Izaguzwe %", Kind::Qty),
        col("qty", "Quantity sold", "Ingano yagurishijwe", Kind::Qty),
        col("revenue", "Revenue", "Amafaranga yinjiye", Kind::Money),
    ];
    let sql = format!(
        "WITH q AS (
             SELECT {issue_key} AS k, count(*) AS issued,
                    count(*) FILTER (WHERE EXISTS (SELECT 1 FROM proforma_line_progress l
                                                    WHERE l.proforma_id = pr.id AND l.converted > 0)) AS any_conv,
                    count(*) FILTER (WHERE ps.status = 'CONVERTED') AS full_conv
               FROM proformas pr JOIN proforma_status ps ON ps.proforma_id = pr.id
              WHERE (pr.issued_at AT TIME ZONE 'Africa/Kigali')::date BETWEEN $1 AND $2
              GROUP BY 1),
         r AS (
             SELECT {sale_key} AS k, sum(si.qty) AS qty, sum(si.line_total) AS revenue
               FROM sale_items si
               JOIN sales s ON s.id = si.sale_id AND s.status = 'POSTED'
               JOIN proforma_items pi ON pi.id = si.proforma_item_id
               JOIN proformas pr ON pr.id = pi.proforma_id
              WHERE (s.posted_at AT TIME ZONE 'Africa/Kigali')::date BETWEEN $1 AND $2
              GROUP BY 1)
         SELECT {name}, coalesce(q.issued, 0), coalesce(q.any_conv, 0), coalesce(q.full_conv, 0),
                CASE WHEN q.issued > 0 THEN round(100.0 * q.any_conv / q.issued, 1) END,
                r.qty, coalesce(r.revenue, 0)
           FROM q FULL JOIN r ON r.k = q.k {join}
          ORDER BY {}",
        order(g, 7)
    );
    let rows = run(&state, &sql, &cols, |a| a.date(from).date(to)).await?;
    let report = Report {
        title_en: "Marketing performance",
        title_rw: "Umusaruro w'abashinzwe kwamamaza",
        cols,
        rows,
        filters: vec![
            period_filter(from, to),
            (
                "Note".into(),
                "Proformas counted by issue date; revenue by sale date".into(),
            ),
        ],
    };
    respond(report, &p).await
}

/// Everything about the business in one table, per store or per day, with a total row. Debts and
/// stock value are today's figures, so only the per-store view has them. Admin only.
async fn business(
    State(state): State<AppState>,
    user: AuthUser,
    Query(p): Query<Params>,
) -> ApiResult<Response> {
    user.require(&[Role::Admin])?;
    let (from, to) = period(&p)?;
    let store = p.store_id;
    let by_day = group(&p, &["store", "day"])? == "day";
    let money = |k, en, rw| col(k, en, rw, Kind::Money);
    let mut cols = vec![
        if by_day { day_col() } else { store_col() },
        col("invoices", "Invoices", "Fagitire", Kind::Int),
        money("net_sales", "Net sales", "Igurisha nyaryo"),
        money("cost", "Cost of goods", "Igiciro cy'ibicuruzwa"),
        money("gross_profit", "Gross profit", "Inyungu mbumbe"),
        money("expenses", "Expenses", "Amafaranga yakoreshejwe"),
        money("net_profit", "Net profit", "Inyungu nyayo"),
        money("cash", "Paid in cash", "Mu ntoki"),
        money("bank", "Paid by bank", "Banki"),
        money("mobile_money", "Paid by mobile money", "Mobile money"),
        money("cheque", "Paid by cheque", "Sheki"),
        money("purchases", "Purchases", "Ibyaguzwe"),
    ];
    if !by_day {
        cols.push(money("owed", "Debts now", "Imyenda ubu"));
        cols.push(money(
            "stock_value",
            "Stock value now",
            "Agaciro k'ububiko ubu",
        ));
    }
    let facts = "WITH facts AS (
             SELECT store_id, day, 0 AS invoices, revenue, cost, gross_profit, expenses, net_profit,
                    0 AS cash, 0 AS bank, 0 AS momo, 0 AS cheque, 0 AS purchases
               FROM net_profit
             UNION ALL
             SELECT store_id, (posted_at AT TIME ZONE 'Africa/Kigali')::date, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
               FROM sales WHERE status = 'POSTED'
             UNION ALL
             SELECT store_id, (paid_at AT TIME ZONE 'Africa/Kigali')::date, 0, 0, 0, 0, 0, 0,
                    CASE WHEN method = 'CASH' THEN amount ELSE 0 END,
                    CASE WHEN method = 'BANK' THEN amount ELSE 0 END,
                    CASE WHEN method = 'MOBILE_MONEY' THEN amount ELSE 0 END,
                    CASE WHEN method = 'CHEQUE' THEN amount ELSE 0 END, 0
               FROM payments WHERE status = 'POSTED'
             UNION ALL
             SELECT pu.store_id, pu.purchase_date, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                    round(b.qty_received * b.landed_unit_cost, 2)
               FROM purchases pu JOIN batches b ON b.purchase_id = pu.id WHERE pu.status = 'POSTED'
         ), period AS (
             SELECT * FROM facts WHERE day BETWEEN $1 AND $2 AND ($3::uuid IS NULL OR store_id = $3)
         )";
    let sums = "coalesce(sum(f.invoices), 0)::bigint, coalesce(sum(f.revenue), 0), coalesce(sum(f.cost), 0),
                coalesce(sum(f.gross_profit), 0), coalesce(sum(f.expenses), 0), coalesce(sum(f.net_profit), 0),
                coalesce(sum(f.cash), 0), coalesce(sum(f.bank), 0), coalesce(sum(f.momo), 0),
                coalesce(sum(f.cheque), 0), coalesce(sum(f.purchases), 0)";
    let sql = if by_day {
        format!(
            "{facts} SELECT to_char(f.day, 'YYYY-MM-DD'), {sums} FROM period f GROUP BY 1 ORDER BY 1"
        )
    } else {
        format!(
            "{facts}
             SELECT st.name, {sums},
                    (SELECT coalesce(sum(balance), 0) FROM invoice_balances ib WHERE ib.store_id = st.id),
                    (SELECT coalesce(sum(round(ss.quantity * b.landed_unit_cost, 2)), 0)
                       FROM store_stock ss JOIN batches b ON b.id = ss.batch_id WHERE ss.store_id = st.id)
               FROM stores st LEFT JOIN period f ON f.store_id = st.id
              WHERE $3::uuid IS NULL OR st.id = $3
              GROUP BY st.id ORDER BY st.store_type, st.name"
        )
    };
    let rows = run(&state, &sql, &cols, |a| a.date(from).date(to).uuid(store)).await?;
    let report = Report {
        title_en: "Full business report",
        title_rw: "Raporo yuzuye y'ubucuruzi",
        cols,
        rows,
        filters: vec![
            period_filter(from, to),
            ("Store".into(), store_label(&state, store).await?),
        ],
    };
    respond(report, &p).await
}
