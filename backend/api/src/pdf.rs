//! PDF rendering with Typst. Templates and fonts are compiled into the binary; system fonts are
//! not used, so output is identical on every machine.

use std::sync::OnceLock;

use anyhow::{Context, anyhow};
use barcoders::{generators::svg::SVG, sym::code128::Code128};
use chrono::{DateTime, FixedOffset, Utc};
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::json;
use typst::foundations::{Dict, IntoValue};
use typst_as_lib::{TypstEngine, typst_kit_options::TypstKitFontOptions};
use typst_layout::PagedDocument;

use crate::{error::ApiResult, proformas::ProformaDto, sales::SaleDto};

const PROFORMA_TEMPLATE: &str = include_str!("../templates/proforma.typ");
const LABELS_TEMPLATE: &str = include_str!("../templates/batch_labels.typ");
const COMMON_TEMPLATE: &str = include_str!("../templates/common.typ");
const INVOICE_TEMPLATE: &str = include_str!("../templates/invoice.typ");
const REPORT_TEMPLATE: &str = include_str!("../templates/report.typ");
const LOGO: &[u8] = include_bytes!("../assets/logo.png");

pub const COMPANY_NAME: &str = "E,Losung Ltd";
const COMPANY_TIN: &str = "122607808";

fn engine() -> &'static TypstEngine {
    static ENGINE: OnceLock<TypstEngine> = OnceLock::new();
    ENGINE.get_or_init(|| {
        TypstEngine::builder()
            .with_static_source_file_resolver([
                ("proforma.typ", PROFORMA_TEMPLATE),
                ("batch_labels.typ", LABELS_TEMPLATE),
                ("common.typ", COMMON_TEMPLATE),
                ("invoice.typ", INVOICE_TEMPLATE),
                ("report.typ", REPORT_TEMPLATE),
            ])
            .with_static_file_resolver([("logo.png", LOGO)])
            .search_fonts_with(TypstKitFontOptions::new().include_system_fonts(false))
            .build()
    })
}

/// Compiles `template` with `data` exposed to Typst as `sys.inputs.data` (a JSON string).
async fn render(template: &'static str, data: serde_json::Value) -> ApiResult<Vec<u8>> {
    let json = serde_json::to_string(&data).context("serialise pdf data")?;
    let bytes = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> {
        let mut inputs = Dict::new();
        inputs.insert("data".into(), json.into_value());
        let doc: PagedDocument = engine()
            .compile_with_input(template, inputs)
            .output
            .map_err(|e| anyhow!("typst compile failed for {template}: {e}"))?;
        typst_pdf::pdf(&doc, &Default::default()).map_err(|e| anyhow!("pdf export failed: {e:?}"))
    })
    .await
    .context("pdf task panicked")??;
    Ok(bytes)
}

/// Rwanda observes Central Africa Time (UTC+2) all year.
fn kigali(t: DateTime<Utc>) -> DateTime<FixedOffset> {
    t.with_timezone(&FixedOffset::east_opt(2 * 3600).expect("valid offset"))
}

fn date(t: DateTime<Utc>) -> String {
    kigali(t).format("%d/%m/%Y").to_string()
}

/// `1234567.5` → `1,234,567.50`; whole amounts drop the decimals.
pub fn money(v: Decimal) -> String {
    let v = v.round_dp(2);
    let neg = v.is_sign_negative();
    let abs = v.abs();
    let whole = abs.trunc().to_string();
    let mut grouped = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(c);
    }
    let frac = (abs.fract() * Decimal::from(100)).round().to_string();
    let out = if abs.fract().is_zero() {
        grouped
    } else {
        format!("{grouped}.{frac:0>2}")
    };
    if neg { format!("-{out}") } else { out }
}

/// Quantities without trailing zeros: `12.500` → `12.5`.
fn qty(v: Decimal) -> String {
    v.normalize().to_string()
}

pub async fn proforma(p: &ProformaDto) -> ApiResult<Vec<u8>> {
    let rw = p.summary.language == "rw";
    let lines: Vec<_> = p
        .lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            json!({
                "no": i + 1,
                "name": if rw { &l.product_name_rw } else { &l.product_name_en },
                "unit": l.unit,
                "qty": qty(l.qty),
                "unit_price": money(l.unit_price),
                "total": money(l.line_total),
            })
        })
        .collect();
    let data = json!({
        "company": COMPANY_NAME,
        "company_tin": COMPANY_TIN,
        "lang": p.summary.language,
        "number": p.summary.number,
        "issued": date(p.summary.issued_at),
        "valid_until": date(p.summary.valid_until),
        "cancelled": p.summary.cancelled_at.is_some(),
        "customer": {
            "name": p.summary.customer_name,
            "company": p.summary.company_name,
            "phone": p.customer_phone,
            "tin": p.customer_tin,
            "location": p.customer_location,
        },
        "issuer": p.summary.issued_by_name,
        "notes": p.summary.notes,
        "lines": lines,
        "total": money(p.summary.total),
        "currency": "RWF",
    });
    render("proforma.typ", data).await
}

/// `customer` is (phone, tin, location).
pub async fn invoice(
    s: &SaleDto,
    lang: &str,
    customer: (String, Option<String>, Option<String>),
) -> ApiResult<Vec<u8>> {
    let rw = lang == "rw";
    let lines: Vec<_> = s
        .items
        .iter()
        .enumerate()
        .map(|(i, l)| {
            json!({
                "no": i + 1,
                "name": if rw { &l.product_name_rw } else { &l.product_name_en },
                "unit": l.unit,
                "qty": qty(l.qty),
                "unit_price": money(l.unit_price),
                "total": money(l.line_total + l.discount_amount),
            })
        })
        .collect();
    let m = &s.summary;
    let discount = (!m.discount_amount.is_zero()).then(|| {
        json!({ "percent": m.discount_percent.normalize().to_string(), "amount": money(m.discount_amount) })
    });
    let data = json!({
        "company": COMPANY_NAME,
        "lang": lang,
        "number": m.number,
        "issued": m.posted_at.map(date),
        "store": m.store_name,
        "reversed": m.status == "REVERSED",
        "customer": {
            "name": m.customer_name,
            "company": m.company_name,
            "phone": customer.0,
            "tin": customer.1,
            "location": customer.2,
        },
        "seller": m.sold_by_name,
        "notes": m.notes,
        "lines": lines,
        "subtotal": money(m.subtotal),
        "discount": discount,
        "total": money(m.total),
        "paid": money(m.paid.unwrap_or_default()),
        "balance": money(m.balance.unwrap_or(m.total)),
        "as_of": date(Utc::now()),
        "debt": s.installments.iter().filter(|i| !i.outstanding.is_zero()).map(|i| json!({
            "due": i.due_date.format("%d/%m/%Y").to_string(),
            "amount": money(i.outstanding),
        })).collect::<Vec<_>>(),
        "currency": "RWF",
    });
    render("invoice.typ", data).await
}

/// Renders a tabular report; decimals are formatted, totals shown in the last row.
pub async fn report(
    r: &crate::reports::Report,
    rw: bool,
    totals: &[serde_json::Value],
) -> ApiResult<Vec<u8>> {
    use crate::reports::Kind;
    let cell = |kind: Kind, v: &serde_json::Value| -> String {
        match (kind, v) {
            (_, serde_json::Value::Null) => String::new(),
            (Kind::Money, v) => v
                .as_str()
                .and_then(|s| s.parse().ok())
                .map(money)
                .unwrap_or_default(),
            (Kind::Qty, v) => v
                .as_str()
                .and_then(|s| s.parse().ok())
                .map(qty)
                .unwrap_or_default(),
            (Kind::Int, v) => v.to_string(),
            (Kind::Text, v) => v.as_str().unwrap_or_default().to_string(),
        }
    };
    let format_row = |cells: &[serde_json::Value]| -> Vec<String> {
        r.cols
            .iter()
            .zip(cells)
            .map(|(c, v)| cell(c.kind, v))
            .collect()
    };
    let data = json!({
        "company": COMPANY_NAME,
        "title": if rw { r.title_rw } else { r.title_en },
        "generated": date(Utc::now()),
        "filters": r.filters.iter().map(|(k, v)| crate::reports::filter_line(k, v, rw)).collect::<Vec<_>>(),
        "columns": r.cols.iter().map(|c| json!({
            "label": if rw { c.rw } else { c.en },
            "numeric": !matches!(c.kind, Kind::Text),
        })).collect::<Vec<_>>(),
        "rows": r.rows.iter().map(|row| format_row(row)).collect::<Vec<_>>(),
        "totals": format_row(totals),
        "total_label": if rw { "Igiteranyo" } else { "Total" },
        "empty": if rw { "Nta makuru ari muri iki gihe." } else { "No data for this period." },
    });
    render("report.typ", data).await
}

#[derive(Serialize)]
pub struct LabelInput {
    pub purchase_number: String,
    pub product_name: String,
    pub received: DateTime<Utc>,
    pub copies: u32,
}

/// Code 128 (character set B) as an SVG string.
fn barcode_svg(value: &str) -> anyhow::Result<String> {
    let encoded = Code128::new(format!("\u{0181}{value}"))
        .map_err(|e| anyhow!("barcode encode failed for {value}: {e}"))?
        .encode();
    SVG::new(60)
        .generate(&encoded)
        .map_err(|e| anyhow!("barcode svg failed: {e}"))
}

/// A4 sheet of 3 × 8 labels (70 × 37 mm), one per copy.
pub async fn batch_labels(labels: &[LabelInput]) -> ApiResult<Vec<u8>> {
    let mut items = Vec::new();
    for l in labels {
        let svg = barcode_svg(&l.purchase_number)?;
        for _ in 0..l.copies {
            items.push(json!({
                "purchase_number": l.purchase_number,
                "name": l.product_name,
                "received": date(l.received),
                "barcode": svg,
            }));
        }
    }
    render(
        "batch_labels.typ",
        json!({ "company": COMPANY_NAME, "labels": items }),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn money_groups_thousands_and_keeps_cents() {
        let m = |s: &str| money(Decimal::from_str(s).unwrap());
        assert_eq!(m("0"), "0");
        assert_eq!(m("999"), "999");
        assert_eq!(m("1000"), "1,000");
        assert_eq!(m("1234567.5"), "1,234,567.50");
        assert_eq!(m("20500.00"), "20,500");
        assert_eq!(m("-1500.05"), "-1,500.05");
    }

    #[test]
    fn quantities_drop_trailing_zeros() {
        assert_eq!(qty(Decimal::from_str("12.500").unwrap()), "12.5");
        assert_eq!(qty(Decimal::from_str("3.000").unwrap()), "3");
    }

    #[test]
    fn dates_are_in_kigali_time() {
        let t = DateTime::parse_from_rfc3339("2026-12-31T23:30:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(date(t), "01/01/2027");
    }

    #[tokio::test]
    async fn long_cancelled_proforma_renders() {
        let line = json!({ "no": 1, "name": "Prise double USB black with a long descriptive product name",
                           "unit": "pc", "qty": "25", "unit_price": "5,200", "total": "130,000" });
        let data = json!({
            "company": COMPANY_NAME, "company_tin": COMPANY_TIN, "lang": "en", "number": "PRO-2026-000697",
            "issued": "12/01/2026", "valid_until": "11/02/2026", "cancelled": true,
            "customer": { "name": "Munezero", "company": null, "phone": "0788000000", "tin": null, "location": "Musanze" },
            "issuer": "Staff", "notes": "Deliver before noon", "lines": vec![line; 45],
            "total": "5,850,000", "currency": "RWF",
        });
        let pdf = render("proforma.typ", data).await.unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        if let Ok(dir) = std::env::var("PDF_SAMPLE_DIR") {
            std::fs::write(format!("{dir}/proforma-long.pdf"), &pdf).unwrap();
        }
    }

    #[test]
    fn barcode_is_svg() {
        let svg = barcode_svg("PUR-2026-000001").unwrap();
        assert!(svg.starts_with("<svg"), "{svg}");
    }
}
