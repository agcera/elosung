//! Files attached to purchases, transfers, sales, payments and expenses (supplier invoices,
//! delivery notes, receipts). Bytes live in object storage; staff only.

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{
    AppState,
    auth::{AuthUser, Role},
    db,
    error::{ApiError, ApiResult},
    storage,
};

pub const MAX_ATTACHMENT_BYTES: usize = 10 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Purchase,
    Transfer,
    Sale,
    Payment,
    Expense,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Purchase => "purchase",
            Kind::Transfer => "transfer",
            Kind::Sale => "sale",
            Kind::Payment => "payment",
            Kind::Expense => "expense",
        }
    }

    /// The owner columns for an insert: exactly one is set.
    fn owners(self, id: Uuid) -> [Option<Uuid>; 5] {
        let mut owners = [None; 5];
        let i = match self {
            Kind::Purchase => 0,
            Kind::Transfer => 1,
            Kind::Sale => 2,
            Kind::Payment => 3,
            Kind::Expense => 4,
        };
        owners[i] = Some(id);
        owners
    }
}

pub fn router() -> Router<AppState> {
    let limit = || DefaultBodyLimit::max(MAX_ATTACHMENT_BYTES + 1024);
    Router::new()
        .route(
            "/purchases/{id}/attachments",
            get(|s, u, p| list(s, u, p, Kind::Purchase))
                .post(|s, u, p, q, b| upload(s, u, p, q, b, Kind::Purchase))
                .layer(limit()),
        )
        .route(
            "/transfers/{id}/attachments",
            get(|s, u, p| list(s, u, p, Kind::Transfer))
                .post(|s, u, p, q, b| upload(s, u, p, q, b, Kind::Transfer))
                .layer(limit()),
        )
        .route(
            "/sales/{id}/attachments",
            get(|s, u, p| list(s, u, p, Kind::Sale))
                .post(|s, u, p, q, b| upload(s, u, p, q, b, Kind::Sale))
                .layer(limit()),
        )
        .route(
            "/payments/{id}/attachments",
            get(|s, u, p| list(s, u, p, Kind::Payment))
                .post(|s, u, p, q, b| upload(s, u, p, q, b, Kind::Payment))
                .layer(limit()),
        )
        .route(
            "/expenses/{id}/attachments",
            get(|s, u, p| list(s, u, p, Kind::Expense))
                .post(|s, u, p, q, b| upload(s, u, p, q, b, Kind::Expense))
                .layer(limit()),
        )
        .route("/attachments/{id}", get(download).delete(remove))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct AttachmentDto {
    pub id: Uuid,
    pub file_name: String,
    pub content_type: String,
    pub size_bytes: i32,
    pub uploaded_by: Uuid,
    pub uploaded_by_name: String,
    pub uploaded_at: DateTime<Utc>,
}

/// Staff who may see and add files on a document: admins everywhere; store managers only on
/// documents of their own store (either store of a transfer); purchases are admin only.
async fn check_access(
    conn: &mut PgConnection,
    user: &AuthUser,
    kind: Kind,
    id: Uuid,
) -> ApiResult<()> {
    user.require(&[Role::Admin, Role::StoreManager])?;
    let stores: Option<Vec<Uuid>> = match kind {
        Kind::Purchase => {
            user.require(&[Role::Admin])?;
            sqlx::query_scalar("SELECT ARRAY[]::uuid[] FROM purchases WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?
        }
        Kind::Transfer => {
            sqlx::query_scalar(
                "SELECT ARRAY[from_store_id, to_store_id] FROM transfers WHERE id = $1",
            )
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?
        }
        Kind::Sale => {
            sqlx::query_scalar("SELECT ARRAY[store_id] FROM sales WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?
        }
        Kind::Payment => {
            sqlx::query_scalar("SELECT ARRAY[store_id] FROM payments WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?
        }
        Kind::Expense => {
            sqlx::query_scalar("SELECT ARRAY[store_id] FROM expenses WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?
        }
    };
    let stores = stores.ok_or(ApiError::NotFound)?;
    if user.is_admin() || user.store_id.is_some_and(|own| stores.contains(&own)) {
        Ok(())
    } else {
        Err(ApiError::NotFound)
    }
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    kind: Kind,
) -> ApiResult<Json<Vec<AttachmentDto>>> {
    let mut conn = state.db.acquire().await?;
    check_access(&mut conn, &user, kind, id).await?;
    let rows = sqlx::query_as::<_, AttachmentDto>(
        "SELECT a.id, a.file_name, a.content_type, a.size_bytes, a.uploaded_by,
                u.full_name AS uploaded_by_name, a.uploaded_at
           FROM attachments a JOIN users u ON u.id = a.uploaded_by
          WHERE CASE $2 WHEN 'purchase' THEN a.purchase_id WHEN 'transfer' THEN a.transfer_id
                        WHEN 'sale' THEN a.sale_id WHEN 'payment' THEN a.payment_id
                        ELSE a.expense_id END = $1
            AND a.deleted_at IS NULL
          ORDER BY a.uploaded_at, a.id",
    )
    .bind(id)
    .bind(kind.name())
    .fetch_all(&mut *conn)
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
pub struct UploadQuery {
    pub file_name: Option<String>,
}

/// The file type, read from its first bytes rather than trusting the upload's header.
fn sniff(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"%PDF-") {
        Some("application/pdf")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Keeps only the last path segment, without control characters, at most 200 characters.
/// Invisible and direction-changing characters that can disguise a name (e.g. "bill\u{202E}fdp.exe").
fn is_format_char(c: char) -> bool {
    matches!(c,
        '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{2069}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}')
}

/// The name with the extension of the type found in the bytes, so the name cannot claim another type.
fn name_for_type(name: &str, content_type: &str) -> String {
    let (ext, also) = match content_type {
        "application/pdf" => ("pdf", "pdf"),
        "image/jpeg" => ("jpg", "jpeg"),
        "image/png" => ("png", "png"),
        _ => ("webp", "webp"),
    };
    let stem = match name.rsplit_once('.') {
        Some((stem, e)) if !stem.is_empty() => {
            let e = e.to_ascii_lowercase();
            if e == ext || e == also {
                return name.to_string();
            }
            stem
        }
        _ => name,
    };
    let stem: String = stem.chars().take(200 - ext.len() - 1).collect();
    format!("{stem}.{ext}")
}

fn clean_name(raw: &str) -> Option<String> {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = last
        .chars()
        .filter(|c| !c.is_control() && !is_format_char(*c))
        .take(200)
        .collect();
    let name = name.trim().to_string();
    (!name.is_empty() && name != "." && name != "..").then_some(name)
}

async fn upload(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Query(q): Query<UploadQuery>,
    body: Bytes,
    kind: Kind,
) -> ApiResult<(StatusCode, Json<AttachmentDto>)> {
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    check_access(&mut tx, &user, kind, id).await?;
    let Some(file_name) = q.file_name.as_deref().and_then(clean_name) else {
        return Err(ApiError::validation(
            "invalid_file_name",
            "file_name",
            "give the file a name",
        ));
    };
    if body.is_empty() || body.len() > MAX_ATTACHMENT_BYTES {
        return Err(ApiError::validation(
            "invalid_file",
            "file",
            "the file must be at most 10 MB",
        ));
    }
    let Some(content_type) = sniff(&body) else {
        return Err(ApiError::validation(
            "invalid_file",
            "file",
            "use a PDF, JPEG, PNG or WebP file",
        ));
    };
    let file_name = name_for_type(&file_name, content_type);
    let attachment_id = Uuid::now_v7();
    let key = format!("attachments/{attachment_id}");
    let sha = hex::encode(Sha256::digest(&body));
    let size = body.len() as i32;
    storage::put(&state.storage, &key, body).await?;
    let [purchase, transfer, sale, payment, expense] = kind.owners(id);
    let inserted = sqlx::query(
        "INSERT INTO attachments (id, purchase_id, transfer_id, sale_id, payment_id, expense_id,
                                  file_name, content_type, size_bytes, sha256, object_key, uploaded_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(attachment_id)
    .bind(purchase)
    .bind(transfer)
    .bind(sale)
    .bind(payment)
    .bind(expense)
    .bind(&file_name)
    .bind(content_type)
    .bind(size)
    .bind(&sha)
    .bind(&key)
    .bind(user.id)
    .execute(&mut *tx)
    .await;
    if let Err(e) = inserted {
        storage::delete_quietly(&state.storage, &key).await;
        return Err(e.into());
    }
    let dto = sqlx::query_as::<_, AttachmentDto>(
        "SELECT a.id, a.file_name, a.content_type, a.size_bytes, a.uploaded_by,
                u.full_name AS uploaded_by_name, a.uploaded_at
           FROM attachments a JOIN users u ON u.id = a.uploaded_by WHERE a.id = $1",
    )
    .bind(attachment_id)
    .fetch_one(&mut *tx)
    .await?;
    if let Err(e) = tx.commit().await {
        storage::delete_quietly(&state.storage, &key).await;
        return Err(e.into());
    }
    Ok((StatusCode::CREATED, Json(dto)))
}

#[derive(sqlx::FromRow)]
struct Stored {
    purchase_id: Option<Uuid>,
    transfer_id: Option<Uuid>,
    sale_id: Option<Uuid>,
    payment_id: Option<Uuid>,
    expense_id: Option<Uuid>,
    file_name: String,
    content_type: String,
    object_key: String,
}

impl Stored {
    fn owner(&self) -> ApiResult<(Kind, Uuid)> {
        [
            (Kind::Purchase, self.purchase_id),
            (Kind::Transfer, self.transfer_id),
            (Kind::Sale, self.sale_id),
            (Kind::Payment, self.payment_id),
            (Kind::Expense, self.expense_id),
        ]
        .into_iter()
        .find_map(|(k, id)| id.map(|id| (k, id)))
        .ok_or_else(|| ApiError::Internal(anyhow::anyhow!("attachment without an owner")))
    }
}

async fn load_visible(conn: &mut PgConnection, user: &AuthUser, id: Uuid) -> ApiResult<Stored> {
    user.require(&[Role::Admin, Role::StoreManager])?;
    let row: Stored = sqlx::query_as(
        "SELECT purchase_id, transfer_id, sale_id, payment_id, expense_id, file_name, content_type, object_key
           FROM attachments WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(ApiError::NotFound)?;
    let (kind, owner) = row.owner()?;
    check_access(conn, user, kind, owner).await?;
    Ok(row)
}

/// `filename*` (RFC 6266/5987) carries the real name; the ASCII `filename` is a safe fallback.
fn disposition(name: &str) -> String {
    let ascii: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || " ._-()".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let encoded: String = name
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"._-".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}

async fn download(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Response> {
    let row = load_visible(&mut *state.db.acquire().await?, &user, id).await?;
    let bytes = storage::get(&state.storage, &row.object_key).await?;
    Ok((
        [
            (header::CONTENT_TYPE, row.content_type),
            (header::CONTENT_DISPOSITION, disposition(&row.file_name)),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
            (header::CACHE_CONTROL, "private, no-store".to_string()),
            (header::CONTENT_SECURITY_POLICY, "sandbox".to_string()),
        ],
        bytes,
    )
        .into_response())
}

/// Admin only. The row and the stored file are kept for the record; the file stops being listed.
async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    user.require(&[Role::Admin])?;
    let mut tx = db::begin(&state.db, &user.ctx).await?;
    load_visible(&mut tx, &user, id).await?;
    sqlx::query("UPDATE attachments SET deleted_at = now(), deleted_by = $2 WHERE id = $1")
        .bind(id)
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_lose_paths_and_control_characters() {
        assert_eq!(
            clean_name("C:\\docs\\bill.pdf").as_deref(),
            Some("bill.pdf")
        );
        assert_eq!(clean_name("../../etc/passwd").as_deref(), Some("passwd"));
        assert_eq!(clean_name("a\u{0}b\n.pdf").as_deref(), Some("ab.pdf"));
        assert_eq!(clean_name("  "), None);
        assert_eq!(
            clean_name("bill\u{202E}fdp.exe").as_deref(),
            Some("billfdp.exe")
        );
        assert_eq!(clean_name("\u{200B}\u{FEFF}"), None);
    }

    #[test]
    fn the_name_carries_the_detected_type() {
        assert_eq!(name_for_type("bill.exe", "application/pdf"), "bill.pdf");
        assert_eq!(name_for_type("bill.PDF", "application/pdf"), "bill.PDF");
        assert_eq!(name_for_type("photo.jpeg", "image/jpeg"), "photo.jpeg");
        assert_eq!(name_for_type("photo.png", "image/jpeg"), "photo.jpg");
        assert_eq!(name_for_type("scan", "image/webp"), "scan.webp");
        assert_eq!(name_for_type(".hidden", "image/png"), ".hidden.png");
        assert_eq!(
            name_for_type(&"a".repeat(200), "application/pdf")
                .chars()
                .count(),
            200
        );
        assert_eq!(clean_name(".."), None);
    }

    #[test]
    fn disposition_cannot_break_out_of_the_header() {
        let d = disposition("a\"; x=y.pdf");
        assert!(d.starts_with("attachment; filename=\"a__ x_y.pdf\";"));
        assert!(d.ends_with("filename*=UTF-8''a%22%3B%20x%3Dy.pdf"));
    }

    #[test]
    fn file_types_come_from_the_bytes() {
        assert_eq!(sniff(b"%PDF-1.7"), Some("application/pdf"));
        assert_eq!(sniff(b"<html>"), None);
    }
}
