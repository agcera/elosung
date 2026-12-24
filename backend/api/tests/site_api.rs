//! Business settings, product images, the public website API and quote requests.

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

struct Fx {
    a: App,
    admin: String,
    socket: String,
    cable: String,
}

fn id(v: &Value) -> String {
    v["id"].as_str().unwrap().to_string()
}

const PNG_HEADER: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

async fn setup(pool: PgPool) -> Fx {
    let a = app(pool);
    let admin = admin_token(&a).await;
    main_store(&a).await;
    let cat = a
        .post(
            "/categories",
            &admin,
            json!({ "name_en": "Electrical", "name_rw": "Amashanyarazi" }),
        )
        .await;
    let product = |name: &str, price: &str| {
        json!({ "category_id": id(&cat.body), "name_en": name, "name_rw": name,
                "unit": "pc", "min_stock": "0", "price": price })
    };
    let socket = a.post("/products", &admin, product("Socket", "3000")).await;
    let cable = a.post("/products", &admin, product("Cable", "1000")).await;
    assert_eq!(cable.status, StatusCode::CREATED, "{:?}", cable.body);
    let supplier = a
        .post(
            "/suppliers",
            &admin,
            json!({ "company_name": "Supply Co", "contact_person": "Sam", "phone": "0788000000" }),
        )
        .await;
    let res = a
        .post(
            "/purchases",
            &admin,
            json!({ "supplier_id": id(&supplier.body), "purchase_date": "2026-12-01",
                    "items": [{ "product_id": id(&socket.body), "qty": "5", "unit_cost": "2000" }] }),
        )
        .await;
    assert_eq!(res.status, StatusCode::CREATED, "{:?}", res.body);
    Fx {
        socket: id(&socket.body),
        cable: id(&cable.body),
        a,
        admin,
    }
}

async fn public(a: &App, path: &str) -> Res {
    a.call("GET", path, None, None, &[]).await
}

async fn settings_body(fx: &Fx) -> Value {
    let res = fx.a.get("/settings", &fx.admin).await;
    assert_eq!(res.status, StatusCode::OK, "{:?}", res.body);
    res.body
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn admin_edits_settings_and_proformas_use_the_default_validity(pool: PgPool) {
    let fx = setup(pool).await;
    let mut s = settings_body(&fx).await;
    assert_eq!(s["proforma_validity_days"], 30);
    assert_eq!(s["show_prices"], false);

    s["proforma_validity_days"] = json!(0);
    let bad =
        fx.a.call("PUT", "/settings", Some(&fx.admin), Some(s.clone()), &[])
            .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
    s["proforma_validity_days"] = json!(14);
    s["company_email"] = json!("not-an-email");
    let bad =
        fx.a.call("PUT", "/settings", Some(&fx.admin), Some(s.clone()), &[])
            .await;
    assert_eq!(bad.body["error"]["code"], "invalid_email");

    s["company_email"] = json!("sales@example.test");
    s["about_en"] = json!("  We sell sockets.  ");
    let ok =
        fx.a.call("PUT", "/settings", Some(&fx.admin), Some(s), &[])
            .await;
    assert_eq!(ok.status, StatusCode::OK, "{:?}", ok.body);
    assert_eq!(ok.body["about_en"], "We sell sockets.");
    assert_eq!(ok.body["proforma_validity_days"], 14);

    let marketer = staff_token(&fx.a, &fx.admin, "MARKETER", "m@example.test", None).await;
    assert_eq!(
        fx.a.get("/settings", &marketer).await.status,
        StatusCode::FORBIDDEN
    );
    let proforma = fx
        .a
        .post(
            "/proformas",
            &marketer,
            json!({ "new_customer": { "full_name": "Buyer", "phone": "0788111222" }, "language": "en",
                    "items": [{ "product_id": fx.socket, "qty": "1" }] }),
        )
        .await;
    assert_eq!(proforma.status, StatusCode::CREATED, "{:?}", proforma.body);
    let issued =
        chrono::DateTime::parse_from_rfc3339(proforma.body["issued_at"].as_str().unwrap()).unwrap();
    let until =
        chrono::DateTime::parse_from_rfc3339(proforma.body["valid_until"].as_str().unwrap())
            .unwrap();
    assert_eq!((until - issued).num_days(), 14);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn product_images_are_checked_stored_and_served_publicly(pool: PgPool) {
    let fx = setup(pool).await;
    let path = format!("/products/{}/image", fx.socket);
    let fake =
        fx.a.send_bytes(
            "PUT",
            &path,
            &fx.admin,
            "image/png",
            b"<svg></svg>".to_vec(),
        )
        .await;
    assert_eq!(fake.body["error"]["code"], "invalid_image");
    let big =
        fx.a.send_bytes(
            "PUT",
            &path,
            &fx.admin,
            "image/png",
            [PNG_HEADER, &vec![0u8; 5 * 1024 * 1024]].concat(),
        )
        .await;
    assert_ne!(big.status, StatusCode::OK);
    let broken =
        fx.a.send_bytes("PUT", &path, &fx.admin, "image/png", PNG_HEADER.to_vec())
            .await;
    assert_eq!(broken.body["error"]["code"], "invalid_image");

    let ok =
        fx.a.send_bytes("PUT", &path, &fx.admin, "image/png", png(3200, 800, 90))
            .await;
    assert_eq!(ok.status, StatusCode::OK, "{:?}", ok.body);
    let key = ok.body["image_key"].as_str().unwrap().to_string();
    let product =
        fx.a.get(&format!("/products/{}", fx.socket), &fx.admin)
            .await;
    assert_eq!(product.body["image_key"], key.as_str());

    let req = axum::http::Request::builder()
        .uri(format!(
            "/api/v1/public/products/{}/image?v={key}",
            fx.socket
        ))
        .body(axum::body::Body::empty())
        .unwrap();
    let (status, ctype, bytes) = fx.a.raw_unauthenticated(req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ctype, "image/webp");
    let shown = image::load_from_memory_with_format(&bytes, image::ImageFormat::WebP).unwrap();
    assert_eq!(
        (shown.width(), shown.height()),
        (1600, 400),
        "shrunk to the longest side"
    );

    let popular = public(&fx.a, "/public/products").await;
    assert_eq!(popular.body["items"][0]["id"], fx.cable.as_str());
    let photos = public(&fx.a, "/public/products?sort=photos").await;
    assert_eq!(photos.body["items"][0]["id"], fx.socket.as_str());

    let marketer = staff_token(&fx.a, &fx.admin, "MARKETER", "m@example.test", None).await;
    let denied =
        fx.a.send_bytes("PUT", &path, &marketer, "image/png", png(8, 8, 1))
            .await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN);

    let gone = fx.a.call("DELETE", &path, Some(&fx.admin), None, &[]).await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT);
    let missing = public(&fx.a, &format!("/public/products/{}/image", fx.socket)).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn public_catalogue_hides_quantities_and_prices_until_enabled(pool: PgPool) {
    let fx = setup(pool).await;
    let site = public(&fx.a, "/public/site").await;
    assert_eq!(site.status, StatusCode::OK);
    assert_eq!(site.body["categories"][0]["name_en"], "Electrical");
    assert!(site.body.get("proforma_validity_days").is_none());

    let list = public(&fx.a, "/public/products?sort=name").await;
    assert_eq!(list.status, StatusCode::OK, "{:?}", list.body);
    assert_eq!(list.body["total"], 2);
    let items = list.body["items"].as_array().unwrap();
    assert_eq!(items[0]["name_en"], "Cable");
    assert_eq!(items[0]["in_stock"], false);
    assert_eq!(items[1]["in_stock"], true);
    assert!(
        items
            .iter()
            .all(|p| p["price"].is_null() && p.get("quantity").is_none())
    );
    let priced = public(&fx.a, "/public/products?sort=price_asc").await;
    assert_eq!(priced.status, StatusCode::UNPROCESSABLE_ENTITY);

    let mut s = settings_body(&fx).await;
    s["show_prices"] = json!(true);
    fx.a.call("PUT", "/settings", Some(&fx.admin), Some(s), &[])
        .await;
    let priced = public(&fx.a, "/public/products?sort=price_desc").await;
    assert_eq!(priced.body["items"][0]["name_en"], "Socket");
    assert_eq!(priced.body["items"][0]["price"], "3000.00");

    let search = public(&fx.a, "/public/products?q=sock&per_page=1&page=1").await;
    assert_eq!(search.body["total"], 1);
    assert_eq!(search.body["items"][0]["id"], fx.socket.as_str());
    let page2 = public(&fx.a, "/public/products?sort=name&per_page=1&page=2").await;
    assert_eq!(page2.body["items"][0]["name_en"], "Socket");

    fx.a.patch(
        &format!("/products/{}", fx.cable),
        &fx.admin,
        json!({ "is_active": false }),
    )
    .await;
    let active = public(&fx.a, "/public/products").await;
    assert_eq!(active.body["total"], 1);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn quote_requests_are_stored_emailed_and_handled(pool: PgPool) {
    let fx = setup(pool).await;
    let send = |body: Value| {
        fx.a.call("POST", "/public/quote-requests", None, Some(body), &[])
    };
    let empty = send(json!({ "name": "Ann", "phone": "0788123456", "items": [] })).await;
    assert_eq!(empty.status, StatusCode::UNPROCESSABLE_ENTITY);
    let bad_phone = send(json!({ "name": "Ann", "phone": "abc", "message": "Hi" })).await;
    assert_eq!(bad_phone.body["error"]["code"], "invalid_phone");

    let ok = send(json!({ "name": "Ann", "phone": "0788 123 456", "company": "Ann Shop",
                          "items": [{ "product_id": fx.socket, "qty": "12" }], "message": "Delivery to Huye?" }))
        .await;
    assert_eq!(ok.status, StatusCode::CREATED, "{:?}", ok.body);
    let mail = fx.a.emails_to("info@example.com").await;
    assert_eq!(mail.len(), 1);
    assert!(mail[0].text.contains("Socket × 12"), "{}", mail[0].text);
    assert!(
        mail[0]
            .text
            .contains("https://app.example.test/quote-requests"),
        "{}",
        mail[0].text
    );

    let stores = fx.a.get("/stores", &fx.admin).await;
    let main = stores.body[0]["id"].as_str().unwrap().parse().unwrap();
    let manager = staff_token(
        &fx.a,
        &fx.admin,
        "STORE_MANAGER",
        "mgr@example.test",
        Some(main),
    )
    .await;
    assert_eq!(
        fx.a.get("/quote-requests", &manager).await.status,
        StatusCode::FORBIDDEN
    );
    let marketer = staff_token(&fx.a, &fx.admin, "MARKETER", "m@example.test", None).await;
    let list = fx.a.get("/quote-requests?status=NEW", &marketer).await;
    assert_eq!(list.body["total"], 1);
    assert_eq!(list.body["items"][0]["items"][0]["name"], "Socket");
    let done =
        fx.a.call(
            "POST",
            &format!("/quote-requests/{}/handled", id(&ok.body)),
            Some(&marketer),
            None,
            &[],
        )
        .await;
    assert_eq!(done.status, StatusCode::NO_CONTENT);
    let handled = fx.a.get("/quote-requests?status=HANDLED", &fx.admin).await;
    assert_eq!(handled.body["items"][0]["handled_by_name"], "Staff");

    // Five per hour per address, rejected ones included: two more fit, the third is refused.
    let mut last = StatusCode::OK;
    for _ in 0..3 {
        last = send(json!({ "name": "Ann", "phone": "0788123456", "message": "Hi" }))
            .await
            .status;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn a_quote_request_becomes_a_proforma_emailed_to_the_customer(pool: PgPool) {
    let fx = setup(pool).await;
    let quote =
        fx.a.call(
            "POST",
            "/public/quote-requests",
            None,
            Some(
                json!({ "name": "Ann", "phone": "0788123456", "email": "ann@example.test",
                         "items": [{ "product_id": fx.socket, "qty": "2" }] }),
            ),
            &[],
        )
        .await;
    assert_eq!(quote.status, StatusCode::CREATED, "{:?}", quote.body);
    let marketer = staff_token(&fx.a, &fx.admin, "MARKETER", "m@example.test", None).await;
    let body = json!({ "new_customer": { "full_name": "Ann", "phone": "0788123456", "email": "ann@example.test" },
                       "quote_request_id": id(&quote.body),
                       "items": [{ "product_id": fx.socket, "qty": "2" }] });
    let pf = fx.a.post("/proformas", &marketer, body.clone()).await;
    assert_eq!(pf.status, StatusCode::CREATED, "{:?}", pf.body);

    let handled = fx.a.get("/quote-requests?status=HANDLED", &marketer).await;
    assert_eq!(
        handled.body["items"][0]["proforma_number"],
        pf.body["number"]
    );
    let again = fx.a.post("/proformas", &marketer, body).await;
    assert_eq!(again.body["error"]["code"], "quote_already_converted");

    let mail = fx.a.emails_to("ann@example.test").await;
    assert_eq!(
        mail.len(),
        1,
        "one proforma email; the refused one sends nothing"
    );
    let pdf = &mail[0].attachments[0];
    assert_eq!(pdf.content_type, "application/pdf");
    assert!(pdf.bytes.starts_with(b"%PDF"));
    assert!(
        mail[0]
            .subject
            .contains(pf.body["number"].as_str().unwrap())
    );
}
