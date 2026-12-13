//! Business settings, product images, the public website API and quote requests.

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use chrono::{DateTime, Utc};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, imageops::FilterType};
use image_webp::{ColorType, EncoderParams, WebPEncoder};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    AppState,
    auth::{AuthUser, Ctx, Role},
    db,
    error::{ApiError, ApiResult},
    pagination::{Page, PageParams, like},
    storage,
};

pub const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;
const QUOTE_HANDLERS: &[Role] = &[Role::Admin, Role::Marketer];

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/settings", get(get_settings).put(put_settings))
        .route(
            "/products/{id}/image",
            put(put_image)
                .delete(delete_image)
                .layer(DefaultBodyLimit::max(MAX_IMAGE_BYTES + 1024)),
        )
        .route("/quote-requests", get(list_quote_requests))
        .route("/quote-requests/{id}", get(get_quote_request))
        .route("/quote-requests/{id}/handled", post(mark_handled))
        .route("/public/site", get(public_site))
        .route("/public/products", get(public_products))
        .route("/public/products/{id}/image", get(get_image))
        .route("/public/quote-requests", post(create_quote_request))
}

// Settings ---------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Settings {
    pub proforma_validity_days: i64,
    pub company_phone: String,
    pub company_email: String,
    pub company_address: String,
    pub company_hours: String,
    pub tagline_en: String,
    pub tagline_rw: String,
    pub about_en: String,
    pub about_rw: String,
    pub show_prices: bool,
}

const KEYS: &[&str] = &[
    "proforma.validity_days",
    "company.phone",
    "company.email",
    "company.address",
    "company.hours",
    "company.tagline_en",
    "company.tagline_rw",
    "company.about_en",
    "company.about_rw",
    "public.show_prices",
];

pub async fn load_settings(db: &sqlx::PgPool) -> ApiResult<Settings> {
    let rows: Vec<(String, Value)> =
        sqlx::query_as("SELECT key, value FROM settings WHERE key = ANY($1)")
            .bind(KEYS)
            .fetch_all(db)
            .await?;
    let get = |k: &str| rows.iter().find(|(key, _)| key == k).map(|(_, v)| v);
    let text = |k: &str| {
        get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    Ok(Settings {
        proforma_validity_days: get("proforma.validity_days")
            .and_then(Value::as_i64)
            .unwrap_or(30),
        company_phone: text("company.phone"),
        company_email: text("company.email"),
        company_address: text("company.address"),
        company_hours: text("company.hours"),
        tagline_en: text("company.tagline_en"),
        tagline_rw: text("company.tagline_rw"),
        about_en: text("company.about_en"),
        about_rw: text("company.about_rw"),
        show_prices: get("public.show_prices")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

async fn get_settings(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Settings>> {
    user.require(&[Role::Admin])?;
    load_settings(&state.db).await.map(Json)
}

fn limited_text(v: &str, field: &'static str, max: usize) -> ApiResult<String> {
    let v = v.trim();
    if v.chars().count() > max {
        return Err(ApiError::validation(
            "too_long",
            field,
            format!("{field} must be at most {max} characters"),
        ));
    }
    Ok(v.to_string())
}

async fn put_settings(
    State(state): State<AppState>,
    user: AuthUser,
    Json(s): Json<Settings>,
) -> ApiResult<Json<Settings>> {
    user.require(&[Role::Admin])?;
    save_settings(&state, &user.ctx, Some(user.id), &s).await?;
    load_settings(&state.db).await.map(Json)
}

/// Validates and stores the settings; shared by the settings screen and the prod seed.
pub async fn save_settings(
    state: &AppState,
    ctx: &db::RequestContext,
    actor: Option<Uuid>,
    s: &Settings,
) -> ApiResult<()> {
    if !(1..=crate::proformas::MAX_VALID_DAYS).contains(&s.proforma_validity_days) {
        return Err(ApiError::validation(
            "invalid_validity",
            "proforma_validity_days",
            "validity must be 1–365 days",
        ));
    }
    let email = limited_text(&s.company_email, "company_email", 254)?;
    if !email.is_empty() && !email.contains('@') {
        return Err(ApiError::validation(
            "invalid_email",
            "company_email",
            "enter a valid email address",
        ));
    }
    let values: Vec<(&str, Value)> = vec![
        ("proforma.validity_days", json!(s.proforma_validity_days)),
        (
            "company.phone",
            json!(limited_text(&s.company_phone, "company_phone", 40)?),
        ),
        ("company.email", json!(email)),
        (
            "company.address",
            json!(limited_text(&s.company_address, "company_address", 300)?),
        ),
        (
            "company.hours",
            json!(limited_text(&s.company_hours, "company_hours", 200)?),
        ),
        (
            "company.tagline_en",
            json!(limited_text(&s.tagline_en, "tagline_en", 200)?),
        ),
        (
            "company.tagline_rw",
            json!(limited_text(&s.tagline_rw, "tagline_rw", 200)?),
        ),
        (
            "company.about_en",
            json!(limited_text(&s.about_en, "about_en", 3000)?),
        ),
        (
            "company.about_rw",
            json!(limited_text(&s.about_rw, "about_rw", 3000)?),
        ),
        ("public.show_prices", json!(s.show_prices)),
    ];
    let mut tx = db::begin(&state.db, ctx).await?;
    for (key, value) in values {
        sqlx::query(
            "INSERT INTO settings (key, value, updated_by, updated_at) VALUES ($1, $2, $3, now())
             ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_by = EXCLUDED.updated_by,
                                            updated_at = now()
             WHERE settings.value IS DISTINCT FROM EXCLUDED.value",
        )
        .bind(key)
        .bind(value)
        .bind(actor)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

// Product images -----------------------------------------------------------------

/// The image type, read from the file's first bytes rather than trusting the upload's header.
fn sniff(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(ImageFormat::Jpeg)
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(ImageFormat::Png)
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(ImageFormat::WebP)
    } else {
        None
    }
}

/// Longest side of a stored product picture, in pixels.
const MAX_IMAGE_SIDE: u32 = 1600;
const WEBP_QUALITY: u8 = 80;

/// Decodes the upload, applies its EXIF rotation, shrinks it to `MAX_IMAGE_SIDE` and
/// re-encodes it as lossy WebP. Returns `None` when the bytes are not a readable image.
fn to_webp(bytes: &[u8], format: ImageFormat) -> Option<Vec<u8>> {
    let mut reader = ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    limits.max_alloc = Some(512 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().ok()?;
    let mut img = DynamicImage::from_decoder(decoder).ok()?;
    img.apply_orientation(orientation);
    if img.width() > MAX_IMAGE_SIDE || img.height() > MAX_IMAGE_SIDE {
        img = img.resize(MAX_IMAGE_SIDE, MAX_IMAGE_SIDE, FilterType::Lanczos3);
    }
    let (w, h) = (img.width(), img.height());
    let (pixels, color) = if img.color().has_alpha() {
        (img.into_rgba8().into_raw(), ColorType::Rgba8)
    } else {
        (img.into_rgb8().into_raw(), ColorType::Rgb8)
    };
    let mut out = Vec::new();
    let mut encoder = WebPEncoder::new(&mut out);
    let mut params = EncoderParams::default();
    params.use_lossy = true;
    params.lossy_quality = WEBP_QUALITY;
    encoder.set_params(params);
    encoder.encode(&pixels, w, h, color).ok()?;
    Some(out)
}

async fn put_image(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    body: Bytes,
) -> ApiResult<Json<Value>> {
    user.require(&[Role::Admin])?;
    if body.is_empty() || body.len() > MAX_IMAGE_BYTES {
        return Err(ApiError::validation(
            "invalid_image",
            "image",
            "the image must be at most 5 MB",
        ));
    }
    let invalid =
        || ApiError::validation("invalid_image", "image", "use a JPEG, PNG or WebP image");
    let format = sniff(&body).ok_or_else(invalid)?;
    let body = tokio::task::spawn_blocking(move || to_webp(&body, format))
        .await
        .map_err(|e| ApiError::Internal(e.into()))?
        .ok_or_else(invalid)?;
    let body = Bytes::from(body);
    let content_type = "image/webp";
    let sha = hex::encode(Sha256::digest(&body));
    let key = format!("products/{id}/{sha}");
    let size = body.len() as i32;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let old_key: Option<String> = sqlx::query_scalar(
        "SELECT object_key FROM product_images WHERE product_id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let updated = sqlx::query("UPDATE products SET image_key = $2 WHERE id = $1")
        .bind(id)
        .bind(&sha)
        .execute(&mut *tx)
        .await?;
    if updated.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    storage::put(&state.storage, &key, body).await?;
    sqlx::query(
        "INSERT INTO product_images (product_id, content_type, object_key, size_bytes, sha256, updated_by)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (product_id) DO UPDATE SET content_type = EXCLUDED.content_type,
             object_key = EXCLUDED.object_key, size_bytes = EXCLUDED.size_bytes,
             sha256 = EXCLUDED.sha256, updated_by = EXCLUDED.updated_by, updated_at = now()",
    )
    .bind(id)
    .bind(content_type)
    .bind(&key)
    .bind(size)
    .bind(&sha)
    .bind(user.id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    if let Some(old) = old_key.filter(|old| *old != key) {
        storage::delete_quietly(&state.storage, &old).await;
    }
    Ok(Json(json!({ "image_key": sha })))
}

async fn delete_image(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    user.require(&[Role::Admin])?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let updated = sqlx::query("UPDATE products SET image_key = NULL WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if updated.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    let old_key: Option<String> =
        sqlx::query_scalar("DELETE FROM product_images WHERE product_id = $1 RETURNING object_key")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    tx.commit().await?;
    if let Some(old) = old_key {
        storage::delete_quietly(&state.storage, &old).await;
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn get_image(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let row: Option<(String, String, String)> = sqlx::query_as(
        "SELECT content_type, object_key, sha256 FROM product_images WHERE product_id = $1",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    let (content_type, key, sha) = row.ok_or(ApiError::NotFound)?;
    let etag = format!("\"{sha}\"");
    // URLs carry ?v=<image_key>, so a cached copy never goes stale.
    let cache = (header::CACHE_CONTROL, "public, max-age=31536000, immutable");
    if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        == Some(etag.as_str())
    {
        return Ok((StatusCode::NOT_MODIFIED, [cache]).into_response());
    }
    Ok((
        [
            (header::CONTENT_TYPE, content_type),
            (header::ETAG, etag),
            (header::CACHE_CONTROL, cache.1.to_string()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
        ],
        storage::get(&state.storage, &key).await?,
    )
        .into_response())
}

// Public website -------------------------------------------------------------------

#[derive(Serialize, sqlx::FromRow)]
pub struct PublicCategory {
    pub id: Uuid,
    pub name_en: String,
    pub name_rw: String,
}

#[derive(Serialize)]
pub struct PublicSite {
    pub phone: String,
    pub email: String,
    pub address: String,
    pub hours: String,
    pub tagline_en: String,
    pub tagline_rw: String,
    pub about_en: String,
    pub about_rw: String,
    pub show_prices: bool,
    pub categories: Vec<PublicCategory>,
}

async fn public_site(State(state): State<AppState>) -> ApiResult<Json<PublicSite>> {
    let s = load_settings(&state.db).await?;
    let categories = sqlx::query_as(
        "SELECT c.id, c.name_en, c.name_rw FROM categories c
          WHERE c.is_active AND EXISTS (SELECT 1 FROM products p WHERE p.category_id = c.id AND p.is_active)
          ORDER BY lower(c.name_en)",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(PublicSite {
        phone: s.company_phone,
        email: s.company_email,
        address: s.company_address,
        hours: s.company_hours,
        tagline_en: s.tagline_en,
        tagline_rw: s.tagline_rw,
        about_en: s.about_en,
        about_rw: s.about_rw,
        show_prices: s.show_prices,
        categories,
    }))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct PublicProduct {
    pub id: Uuid,
    pub category_id: Uuid,
    pub category_en: String,
    pub category_rw: String,
    pub name_en: String,
    pub name_rw: String,
    pub description: Option<String>,
    pub brand: Option<String>,
    pub unit: String,
    pub image_key: Option<String>,
    pub in_stock: bool,
    /// Only when the owner chose to show prices on the website.
    pub price: Option<Decimal>,
}

#[derive(Deserialize)]
pub struct PublicProductQuery {
    pub q: Option<String>,
    pub category_id: Option<Uuid>,
    pub sort: Option<String>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

async fn public_products(
    State(state): State<AppState>,
    Query(f): Query<PublicProductQuery>,
) -> ApiResult<Json<Page<PublicProduct>>> {
    let show_prices = load_settings(&state.db).await?.show_prices;
    let order = match f.sort.as_deref().unwrap_or("popular") {
        "popular" => "sold DESC, p.created_at DESC",
        "name" => "lower(p.name_en)",
        "newest" => "p.created_at DESC",
        "price_asc" if show_prices => "cp.price ASC NULLS LAST, lower(p.name_en)",
        "price_desc" if show_prices => "cp.price DESC NULLS LAST, lower(p.name_en)",
        _ => {
            return Err(ApiError::validation(
                "invalid_sort",
                "sort",
                "unknown sort order",
            ));
        }
    };
    let pg = PageParams {
        page: f.page,
        per_page: Some(f.per_page.unwrap_or(12).clamp(1, 48)),
    };
    let search = like(&f.q);
    let from = "FROM products p
          JOIN categories c ON c.id = p.category_id";
    let filter = "WHERE p.is_active AND c.is_active
           AND ($1::text IS NULL OR lower(p.name_en) LIKE $1 OR lower(p.name_rw) LIKE $1
                OR lower(coalesce(p.brand, '')) LIKE $1 OR lower(coalesce(p.description, '')) LIKE $1)
           AND ($2::uuid IS NULL OR p.category_id = $2)";
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) {from} {filter}"
    )))
    .bind(&search)
    .bind(f.category_id)
    .fetch_one(&state.db)
    .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT p.id, p.category_id, c.name_en AS category_en, c.name_rw AS category_rw,
                p.name_en, p.name_rw, p.description, p.brand, p.unit, p.image_key,
                coalesce(a.quantity, 0) > 0 AS in_stock,
                CASE WHEN $3 THEN cp.price END AS price
           {from}
           LEFT JOIN product_availability a ON a.product_id = p.id
           LEFT JOIN LATERAL (
               SELECT price FROM product_prices
                WHERE product_id = p.id AND valid_from <= now() AND (valid_to IS NULL OR valid_to > now())
           ) cp ON true
           LEFT JOIN LATERAL (
               SELECT coalesce(sum(si.qty), 0) AS sold
                 FROM sale_items si JOIN sales s ON s.id = si.sale_id
                WHERE si.product_id = p.id AND s.status = 'POSTED'
                  AND s.posted_at > now() - interval '90 days'
           ) pop ON true
          {filter}
          ORDER BY {order}, p.id
          LIMIT $4 OFFSET $5"
    )))
    .bind(&search)
    .bind(f.category_id)
    .bind(show_prices)
    .bind(pg.per_page())
    .bind(pg.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(pg.wrap(items, total)))
}

// Quote requests -------------------------------------------------------------------

#[derive(Deserialize)]
pub struct QuoteItemIn {
    pub product_id: Uuid,
    pub qty: Decimal,
}

#[derive(Deserialize)]
pub struct QuoteRequestIn {
    pub name: String,
    pub phone: String,
    pub email: Option<String>,
    pub company: Option<String>,
    pub message: Option<String>,
    #[serde(default)]
    pub items: Vec<QuoteItemIn>,
}

fn opt(v: Option<String>, field: &'static str, max: usize) -> ApiResult<Option<String>> {
    match v.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        None => Ok(None),
        Some(v) => limited_text(v, field, max).map(Some),
    }
}

async fn create_quote_request(
    State(state): State<AppState>,
    Ctx(ctx): Ctx,
    Json(req): Json<QuoteRequestIn>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    if !state
        .limits
        .quote_requests
        .check(&format!("quote:ip:{}", ctx.ip.clone().unwrap_or_default()))
    {
        return Err(ApiError::RateLimited);
    }
    let name = limited_text(&req.name, "name", 200)?;
    if name.is_empty() {
        return Err(ApiError::validation("required", "name", "name is required"));
    }
    let phone = limited_text(&req.phone, "phone", 40)?;
    if phone.chars().filter(char::is_ascii_digit).count() < 5 {
        return Err(ApiError::validation(
            "invalid_phone",
            "phone",
            "enter a phone number",
        ));
    }
    let email = opt(req.email, "email", 254)?;
    if email.as_deref().is_some_and(|e| !e.contains('@')) {
        return Err(ApiError::validation(
            "invalid_email",
            "email",
            "enter a valid email address",
        ));
    }
    let company = opt(req.company, "company", 200)?;
    let message = opt(req.message, "message", 2000)?;
    if req.items.is_empty() && message.is_none() {
        return Err(ApiError::validation(
            "required",
            "items",
            "choose a product or write what you need",
        ));
    }
    if req.items.len() > 50 {
        return Err(ApiError::validation(
            "too_many_items",
            "items",
            "at most 50 products",
        ));
    }
    let mut items = Vec::with_capacity(req.items.len());
    for it in &req.items {
        if it.qty <= Decimal::ZERO || it.qty > Decimal::from(1_000_000) {
            return Err(ApiError::validation(
                "invalid_quantity",
                "items",
                "quantities must be positive",
            ));
        }
        let name: Option<String> =
            sqlx::query_scalar("SELECT name_en FROM products WHERE id = $1 AND is_active")
                .bind(it.product_id)
                .fetch_optional(&state.db)
                .await?;
        let name = name.ok_or_else(|| {
            ApiError::validation(
                "unknown_product",
                "items",
                "a chosen product is no longer available",
            )
        })?;
        items.push(json!({ "product_id": it.product_id, "name": name, "qty": it.qty }));
    }

    let mut tx = db::begin(&state.db, &ctx).await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO quote_requests (name, phone, email, company, message, items, ip_address)
         VALUES ($1, $2, $3, $4, $5, $6, $7::inet) RETURNING id",
    )
    .bind(&name)
    .bind(&phone)
    .bind(&email)
    .bind(&company)
    .bind(&message)
    .bind(Value::Array(items.clone()))
    .bind(
        ctx.ip
            .as_deref()
            .filter(|ip| ip.parse::<std::net::IpAddr>().is_ok()),
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    let to = load_settings(&state.db).await?.company_email;
    if to.contains('@') {
        let lines: Vec<String> = items
            .iter()
            .map(|i| {
                format!(
                    "- {} × {}",
                    i["name"].as_str().unwrap_or(""),
                    i["qty"].as_str().unwrap_or("")
                )
            })
            .collect();
        let text = format!(
            "New quote request from the website.\n\nName: {name}\nPhone: {phone}\nEmail: {}\nCompany: {}\n\nProducts:\n{}\n\nMessage:\n{}\n\nFollow up in the app: {}/quote-requests",
            email.as_deref().unwrap_or("-"),
            company.as_deref().unwrap_or("-"),
            if lines.is_empty() {
                "-".to_string()
            } else {
                lines.join("\n")
            },
            message.as_deref().unwrap_or("-"),
            state.config.app_base_url.trim_end_matches('/'),
        );
        crate::auth::routes::deliver(
            &state,
            crate::email::OutgoingEmail {
                to,
                subject: format!("Quote request: {name}"),
                text,
                ..Default::default()
            },
        );
    }
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct QuoteRequestDto {
    pub id: Uuid,
    pub name: String,
    pub phone: String,
    pub email: Option<String>,
    pub company: Option<String>,
    pub message: Option<String>,
    pub items: Value,
    pub status: String,
    pub handled_by_name: Option<String>,
    pub proforma_id: Option<Uuid>,
    pub proforma_number: Option<String>,
    pub handled_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Deserialize)]
pub struct QuoteRequestQuery {
    pub status: Option<String>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

const SELECT_QUOTE: &str = "
    SELECT q.id, q.name, q.phone, q.email, q.company, q.message, q.items, q.status::text AS status,
           u.full_name AS handled_by_name, q.proforma_id, pf.number AS proforma_number, q.handled_at, q.created_at
      FROM quote_requests q LEFT JOIN users u ON u.id = q.handled_by
      LEFT JOIN proformas pf ON pf.id = q.proforma_id";

async fn get_quote_request(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<QuoteRequestDto>> {
    user.require(QUOTE_HANDLERS)?;
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_QUOTE} WHERE q.id = $1"
    )))
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .map(Json)
    .ok_or(ApiError::NotFound)
}

async fn list_quote_requests(
    State(state): State<AppState>,
    user: AuthUser,
    Query(f): Query<QuoteRequestQuery>,
) -> ApiResult<Json<Page<QuoteRequestDto>>> {
    user.require(QUOTE_HANDLERS)?;
    if let Some(s) = f.status.as_deref()
        && s != "NEW"
        && s != "HANDLED"
    {
        return Err(ApiError::validation(
            "invalid_status",
            "status",
            "NEW or HANDLED",
        ));
    }
    let pg = PageParams {
        page: f.page,
        per_page: f.per_page,
    };
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM quote_requests WHERE ($1::text IS NULL OR status::text = $1)",
    )
    .bind(&f.status)
    .fetch_one(&state.db)
    .await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_QUOTE}
          WHERE ($1::text IS NULL OR q.status::text = $1)
          ORDER BY q.created_at DESC
          LIMIT $2 OFFSET $3"
    )))
    .bind(&f.status)
    .bind(pg.per_page())
    .bind(pg.offset())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(pg.wrap(items, total)))
}

async fn mark_handled(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    user.require(QUOTE_HANDLERS)?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    let status: Option<String> =
        sqlx::query_scalar("SELECT status::text FROM quote_requests WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    match status.as_deref() {
        None => return Err(ApiError::NotFound),
        Some("HANDLED") => return Ok(StatusCode::NO_CONTENT),
        _ => {}
    }
    sqlx::query(
        "UPDATE quote_requests SET status = 'HANDLED', handled_by = $2, handled_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(user.id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
