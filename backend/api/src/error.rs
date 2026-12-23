use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

/// API error with a stable machine-readable code; clients translate codes, not messages.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("authentication required")]
    Unauthenticated,
    #[error("invalid credentials")]
    InvalidCredentials,
    #[error("forbidden")]
    Forbidden,
    #[error("not found")]
    NotFound,
    #[error("{message}")]
    Conflict { code: &'static str, message: String },
    #[error("{message}")]
    Validation {
        code: &'static str,
        message: String,
        field: Option<&'static str>,
    },
    #[error("too many requests")]
    RateLimited,
    #[error("csrf token missing or invalid")]
    Csrf,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

pub type ApiResult<T> = Result<T, ApiError>;

impl ApiError {
    pub fn validation(code: &'static str, field: &'static str, message: impl Into<String>) -> Self {
        Self::Validation {
            code,
            message: message.into(),
            field: Some(field),
        }
    }

    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::Conflict {
            code,
            message: message.into(),
        }
    }

    fn parts(&self) -> (StatusCode, &'static str) {
        match self {
            Self::Unauthenticated => (StatusCode::UNAUTHORIZED, "unauthenticated"),
            Self::InvalidCredentials => (StatusCode::UNAUTHORIZED, "invalid_credentials"),
            Self::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
            Self::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            Self::Conflict { code, .. } => (StatusCode::CONFLICT, code),
            Self::Validation { code, .. } => (StatusCode::UNPROCESSABLE_ENTITY, code),
            Self::RateLimited => (StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
            Self::Csrf => (StatusCode::FORBIDDEN, "csrf_failed"),
            Self::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error"),
        }
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        if let Some(db) = err.as_database_error() {
            // Unique violations surface as conflicts; other integrity errors from triggers
            // are business-rule rejections. Raw DB text is never sent to clients.
            match db.code().as_deref() {
                Some("23505") => {
                    return Self::conflict(
                        "duplicate",
                        "a record with these details already exists",
                    );
                }
                Some("23000" | "23503" | "23514" | "23P01") => {
                    tracing::info!(error = %db.message(), "database rule rejected request");
                    let hint = db
                        .try_downcast_ref::<sqlx::postgres::PgDatabaseError>()
                        .and_then(|e| e.hint());
                    let (code, message) = rule_code(db.constraint(), hint);
                    return Self::conflict(code, message);
                }
                _ => {}
            }
        }
        Self::Internal(err.into())
    }
}

/// Maps a DB constraint name or trigger HINT to a stable client code.
fn rule_code(constraint: Option<&str>, hint: Option<&str>) -> (&'static str, &'static str) {
    match (constraint, hint) {
        (Some("store_stock_quantity_check"), _) => {
            ("insufficient_stock", "not enough stock in the store")
        }
        (Some("product_prices_no_overlap"), _) => {
            ("price_overlap", "the price period overlaps another price")
        }
        (Some("transfers_distinct_stores"), _) => {
            ("same_store", "source and destination stores must differ")
        }
        (Some(_), _) if hint.is_none() => ("rule_violation", "the request breaks a business rule"),
        (_, Some("posted_immutable")) => ("posted_immutable", "posted documents cannot be changed"),
        (_, Some("append_only")) => ("append_only", "this record cannot be changed or deleted"),
        (_, Some("role_mismatch")) => ("role_mismatch", "the user does not have the required role"),
        (_, Some("store_scope")) => ("store_scope", "you can only act on your own store"),
        (_, Some("main_store_locked")) => (
            "main_store_locked",
            "the main store cannot be removed or deactivated",
        ),
        (_, Some("main_store_no_trade")) => (
            "main_store_no_trade",
            "the main store only receives purchases and distributes stock",
        ),
        (_, Some("price_required")) => ("price_required", "a product needs a selling price"),
        (_, Some("stock_mismatch")) => (
            "stock_mismatch",
            "stock movements do not match the document",
        ),
        (_, Some("purchase_main_store")) => (
            "purchase_main_store",
            "purchases are received into the main store",
        ),
        (_, Some("purchase_empty")) => ("purchase_empty", "a purchase needs at least one item"),
        (_, Some("proforma_converted")) => (
            "proforma_converted",
            "a proforma with converted lines cannot be cancelled",
        ),
        (_, Some("proforma_mismatch")) => (
            "proforma_mismatch",
            "the proforma line does not match or is no longer valid",
        ),
        (_, Some("proforma_exceeded")) => (
            "proforma_exceeded",
            "the quantity exceeds what remains on the proforma line",
        ),
        (_, Some("price_mismatch")) => (
            "price_mismatch",
            "the price does not match the product price",
        ),
        (_, Some("customer_relink")) => ("customer_relink", "a customer login cannot be relinked"),
        (_, Some("sale_empty")) => ("sale_empty", "a sale needs at least one item"),
        (_, Some("sale_allocation")) => (
            "sale_allocation",
            "every sale line must be fully allocated to batches",
        ),
        (_, Some("discount_not_approved")) => (
            "discount_not_approved",
            "the discount is not approved for this version of the sale",
        ),
        (_, Some("discount_revision")) => (
            "discount_revision",
            "the sale changed since the discount request",
        ),
        (_, Some("discount_state")) => (
            "discount_state",
            "only pending discount requests can be decided",
        ),
        (_, Some("reversal_state")) => ("reversal_state", "only posted documents can be reversed"),
        (_, Some("reversal_has_payments")) => (
            "reversal_has_payments",
            "reverse the payments on this invoice first",
        ),
        (_, Some("allocation_customer")) => (
            "allocation_customer",
            "the payment and the invoice belong to different customers",
        ),
        (_, Some("allocation_overpay")) => (
            "allocation_overpay",
            "the amount exceeds the invoice balance",
        ),
        (_, Some("allocation_state")) => {
            ("allocation_state", "payments apply only to posted invoices")
        }
        (_, Some("allocation_sum")) => (
            "allocation_sum",
            "the payment must be fully allocated to invoices",
        ),
        (_, Some("due_date_required")) => (
            "due_date_required",
            "say when the remaining amount will be paid",
        ),
        (_, Some("movement_reference")) => (
            "movement_reference",
            "the stock movement does not match its document",
        ),
        _ => ("rule_violation", "the request breaks a business rule"),
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = self.parts();
        let message = match &self {
            Self::Internal(err) => {
                tracing::error!(error = ?err, "internal error");
                "internal error".to_string()
            }
            other => other.to_string(),
        };
        let field = match &self {
            Self::Validation { field, .. } => *field,
            _ => None,
        };
        (
            status,
            Json(json!({ "error": { "code": code, "message": message, "field": field } })),
        )
            .into_response()
    }
}
