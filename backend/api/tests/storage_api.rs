//! Files in object storage: attachments, the archive of issued PDFs, and product images.

mod common;
mod fixture;

use axum::{
    body::Body,
    http::{HeaderMap, Request, StatusCode, header},
};
use bytes::Bytes;
use fixture::{PNG, scenario};
use http_body_util::BodyExt;
use object_store::{ObjectStoreExt, path::Path};
use sqlx::PgPool;
use tower::ServiceExt;

use crate::common::App;

async fn get_with_headers(a: &App, path: &str, token: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
    let req = Request::builder()
        .uri(format!("/api/v1{path}"))
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    let res = a.router.clone().oneshot(req).await.unwrap();
    let (status, headers) = (res.status(), res.headers().clone());
    let body = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    (status, headers, body)
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn every_response_carries_security_headers(pool: PgPool) {
    let s = scenario(pool).await;
    let (_, json, _) = get_with_headers(&s.a, "/api/v1/stores", &s.admin).await;
    for (name, value) in [
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "no-referrer"),
        ("cache-control", "no-store"),
        (
            "content-security-policy",
            "default-src 'none'; frame-ancestors 'none'",
        ),
    ] {
        assert_eq!(
            json.get(name).and_then(|v| v.to_str().ok()),
            Some(value),
            "{name}"
        );
    }
}

async fn stored(a: &App, key: &str) -> Option<Bytes> {
    let r = a.state.storage.get(&Path::from(key)).await.ok()?;
    r.bytes().await.ok()
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn store_manager_attaches_a_file_and_downloads_it_safely(pool: PgPool) {
    let s = scenario(pool).await;
    let pdf = b"%PDF-1.7 delivery note".to_vec();
    let up =
        s.a.send_bytes(
            "POST",
            &format!("/sales/{}/attachments?file_name=..%2Fnote%22.pdf", s.posted),
            &s.mgr,
            "application/pdf",
            pdf.clone(),
        )
        .await;
    assert_eq!(up.status, StatusCode::CREATED, "{:?}", up.body);
    assert_eq!(up.body["file_name"], "note\".pdf");
    let id = up.body["id"].as_str().unwrap().to_string();

    let list =
        s.a.get(&format!("/sales/{}/attachments", s.posted), &s.mgr)
            .await;
    assert_eq!(list.body.as_array().unwrap().len(), 1);

    let (status, headers, body) =
        get_with_headers(&s.a, &format!("/attachments/{id}"), &s.mgr).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, pdf);
    assert_eq!(headers[header::CONTENT_TYPE], "application/pdf");
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(headers[header::CONTENT_SECURITY_POLICY], "sandbox");
    let disposition = headers[header::CONTENT_DISPOSITION].to_str().unwrap();
    assert!(
        disposition.starts_with("attachment; filename=\"note_.pdf\""),
        "{disposition}"
    );

    let key = format!("attachments/{id}");
    assert_eq!(stored(&s.a, &key).await.as_deref(), Some(pdf.as_slice()));
    for token in [&s.cust, &s.mkt] {
        let (status, _, _) = get_with_headers(&s.a, &format!("/attachments/{id}"), token).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    // Admin removal hides the file but keeps the row and the stored bytes for the record.
    let del =
        s.a.call(
            "DELETE",
            &format!("/attachments/{id}"),
            Some(&s.admin),
            None,
            &[],
        )
        .await;
    assert_eq!(del.status, StatusCode::NO_CONTENT);
    let list =
        s.a.get(&format!("/sales/{}/attachments", s.posted), &s.mgr)
            .await;
    assert!(list.body.as_array().unwrap().is_empty());
    let (status, _, _) = get_with_headers(&s.a, &format!("/attachments/{id}"), &s.admin).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let kept: bool =
        sqlx::query_scalar("SELECT deleted_at IS NOT NULL FROM attachments WHERE id = $1::uuid")
            .bind(&id)
            .fetch_one(&s.a.state.db)
            .await
            .unwrap();
    assert!(kept);
    assert!(stored(&s.a, &key).await.is_some());
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn uploads_are_checked_by_content_size_and_name(pool: PgPool) {
    let s = scenario(pool).await;
    let path = |q: &str| format!("/expenses/{}/attachments{q}", s.expense);
    let html =
        s.a.send_bytes(
            "POST",
            &path("?file_name=x.pdf"),
            &s.admin,
            "application/pdf",
            b"<html><script>".to_vec(),
        )
        .await;
    assert_eq!(
        html.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{:?}",
        html.body
    );
    let unnamed =
        s.a.send_bytes(
            "POST",
            &path(""),
            &s.admin,
            "application/pdf",
            b"%PDF-1.7".to_vec(),
        )
        .await;
    assert_eq!(unnamed.status, StatusCode::UNPROCESSABLE_ENTITY);
    let mut big = b"%PDF-1.7".to_vec();
    big.resize(10 * 1024 * 1024 + 1, b' ');
    let too_big =
        s.a.send_bytes(
            "POST",
            &path("?file_name=big.pdf"),
            &s.admin,
            "application/pdf",
            big,
        )
        .await;
    assert!(
        too_big.status == StatusCode::PAYLOAD_TOO_LARGE
            || too_big.status == StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        too_big.status
    );
    let rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM attachments WHERE expense_id IS NOT NULL")
            .fetch_one(&s.a.state.db)
            .await
            .unwrap();
    assert_eq!(rows, 0);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn an_issued_invoice_is_served_from_its_archived_copy(pool: PgPool) {
    let s = scenario(pool).await;
    let path = format!("/sales/{}/pdf?lang=en", s.posted);
    let (status, _, first) = s.a.raw(&path, &s.admin).await;
    assert_eq!(status, StatusCode::OK);
    sqlx::query("UPDATE customers SET full_name = 'Renamed After Issue'")
        .execute(&s.a.state.db)
        .await
        .unwrap();
    let (_, _, second) = s.a.raw(&path, &s.mgr).await;
    assert_eq!(first, second, "the issued copy is returned unchanged");
    let copies: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM document_archives WHERE sale_id = $1::uuid AND language = 'en'",
    )
    .bind(&s.posted)
    .fetch_one(&s.a.state.db)
    .await
    .unwrap();
    assert_eq!(copies, 1);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn product_images_live_in_storage_and_old_copies_are_removed(pool: PgPool) {
    let s = scenario(pool).await;
    let old_key: String =
        sqlx::query_scalar("SELECT object_key FROM product_images WHERE product_id = $1::uuid")
            .bind(&s.product)
            .fetch_one(&s.a.state.db)
            .await
            .unwrap();
    assert_eq!(stored(&s.a, &old_key).await.as_deref(), Some(PNG));

    let mut other = PNG.to_vec();
    other.extend_from_slice(b"second");
    let put =
        s.a.send_bytes(
            "PUT",
            &format!("/products/{}/image", s.product),
            &s.admin,
            "image/png",
            other.clone(),
        )
        .await;
    assert_eq!(put.status, StatusCode::OK);
    assert!(
        stored(&s.a, &old_key).await.is_none(),
        "replaced image is deleted"
    );
    let (status, _, body) =
        s.a.raw(&format!("/public/products/{}/image", s.product), &s.cust)
            .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, other);
}
