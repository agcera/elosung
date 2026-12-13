//! Keeps the first issued copy of each invoice (per language) and proforma, so a later
//! download returns exactly what was issued even if templates or data change.

use std::future::Future;

use bytes::Bytes;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{AppState, db, db::RequestContext, error::ApiResult, storage};

#[derive(Clone, Copy, Debug)]
pub enum Doc<'a> {
    Invoice { sale_id: Uuid, lang: &'a str },
    Proforma { proforma_id: Uuid },
}

async fn find(state: &AppState, doc: Doc<'_>) -> ApiResult<Option<String>> {
    Ok(match doc {
        Doc::Invoice { sale_id, lang } => {
            sqlx::query_scalar(
                "SELECT object_key FROM document_archives WHERE sale_id = $1 AND language = $2",
            )
            .bind(sale_id)
            .bind(lang)
            .fetch_optional(&state.db)
            .await?
        }
        Doc::Proforma { proforma_id } => {
            sqlx::query_scalar("SELECT object_key FROM document_archives WHERE proforma_id = $1")
                .bind(proforma_id)
                .fetch_optional(&state.db)
                .await?
        }
    })
}

/// Returns the archived copy, or renders, archives and returns it when none exists yet.
pub async fn fetch_or_store<F>(
    state: &AppState,
    ctx: &RequestContext,
    doc: Doc<'_>,
    render: F,
) -> ApiResult<Bytes>
where
    F: Future<Output = ApiResult<Vec<u8>>>,
{
    if let Some(key) = find(state, doc).await? {
        return storage::get(&state.storage, &key).await;
    }
    let bytes = Bytes::from(render.await?);
    let sha = hex::encode(Sha256::digest(&bytes));
    let key = match doc {
        Doc::Invoice { sale_id, lang } => format!("archive/invoice/{sale_id}/{lang}/{sha}.pdf"),
        Doc::Proforma { proforma_id } => format!("archive/proforma/{proforma_id}/{sha}.pdf"),
    };
    storage::put(&state.storage, &key, bytes.clone()).await?;
    let (sale_id, proforma_id, lang) = match doc {
        Doc::Invoice { sale_id, lang } => (Some(sale_id), None, Some(lang)),
        Doc::Proforma { proforma_id } => (None, Some(proforma_id), None),
    };
    let mut tx = db::begin(&state.db, ctx).await?;
    // A concurrent request may have archived the same document first; its copy wins.
    let inserted = sqlx::query(
        "INSERT INTO document_archives (sale_id, proforma_id, language, sha256, size_bytes, object_key)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT DO NOTHING",
    )
    .bind(sale_id)
    .bind(proforma_id)
    .bind(lang)
    .bind(&sha)
    .bind(bytes.len() as i32)
    .bind(&key)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    if inserted == 1 {
        return Ok(bytes);
    }
    match find(state, doc).await? {
        Some(winner) if winner != key => {
            storage::delete_quietly(&state.storage, &key).await;
            storage::get(&state.storage, &winner).await
        }
        _ => Ok(bytes),
    }
}
