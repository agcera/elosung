//! HTTP-level tests for authentication, sessions, roles and account emails.
//! Email uses the in-memory mailer: these tests prove what is sent, not SMTP delivery.

mod common;

use axum::http::StatusCode;
use common::*;
use elosung_api::users;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

// Bootstrap & activation -----------------------------------------------------

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn bootstrap_admin_activates_and_logs_in(pool: PgPool) {
    let a = app(pool);
    let token = admin_token(&a).await;
    let me = a.call("GET", "/auth/me", Some(&token), None, &[]).await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body["role"], "ADMIN");
    assert!(me.body.get("password_hash").is_none());
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn bootstrap_refuses_second_admin(pool: PgPool) {
    let a = app(pool);
    users::bootstrap_admin(&a.state, ADMIN_EMAIL, "First")
        .await
        .unwrap();
    let err = users::bootstrap_admin(&a.state, "other@example.test", "Second")
        .await
        .unwrap_err();
    assert!(err.to_string().contains("already exists"));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn user_cannot_log_in_before_activation(pool: PgPool) {
    let a = app(pool);
    users::bootstrap_admin(&a.state, ADMIN_EMAIL, "First")
        .await
        .unwrap();
    let res = a.login(ADMIN_EMAIL, ADMIN_PW).await;
    assert_eq!(res.status, StatusCode::UNAUTHORIZED);
    assert_eq!(res.body["error"]["code"], "invalid_credentials");
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn activation_token_is_single_use_and_password_policy_applies(pool: PgPool) {
    let a = app(pool);
    let link = users::bootstrap_admin(&a.state, ADMIN_EMAIL, "First")
        .await
        .unwrap();
    let token = token_from_link(&link);
    let short = a
        .call(
            "POST",
            "/auth/activate",
            None,
            Some(json!({ "token": token, "password": "short" })),
            &[],
        )
        .await;
    assert_eq!(short.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(short.body["error"]["code"], "password_too_short");
    let ok = a
        .call(
            "POST",
            "/auth/activate",
            None,
            Some(json!({ "token": token, "password": ADMIN_PW })),
            &[],
        )
        .await;
    assert_eq!(ok.status, StatusCode::NO_CONTENT);
    let again = a
        .call(
            "POST",
            "/auth/activate",
            None,
            Some(json!({ "token": token, "password": ADMIN_PW })),
            &[],
        )
        .await;
    assert_eq!(again.body["error"]["code"], "token_invalid");
}

// Login & sessions -----------------------------------------------------------

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn wrong_password_and_unknown_user_look_the_same(pool: PgPool) {
    let a = app(pool);
    admin_token(&a).await;
    let wrong = a.login(ADMIN_EMAIL, "not-the-password").await;
    let unknown = a.login("nobody@example.test", "not-the-password").await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    assert_eq!(wrong.body, unknown.body);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn refresh_rotates_and_reuse_revokes_the_family(pool: PgPool) {
    let a = app(pool);
    admin_token(&a).await;
    let first = a.login(ADMIN_EMAIL, ADMIN_PW).await.body;
    let r1 = first["refresh_token"].as_str().unwrap();

    let second = a
        .call(
            "POST",
            "/auth/refresh",
            None,
            Some(json!({ "refresh_token": r1 })),
            &[],
        )
        .await;
    assert_eq!(second.status, StatusCode::OK);
    let access2 = second.body["access_token"].as_str().unwrap().to_string();
    assert_ne!(second.body["refresh_token"], first["refresh_token"]);
    assert_eq!(
        a.call("GET", "/auth/me", Some(&access2), None, &[])
            .await
            .status,
        StatusCode::OK
    );

    // The old access token died with its session.
    let old_access = first["access_token"].as_str().unwrap();
    assert_eq!(
        a.call("GET", "/auth/me", Some(old_access), None, &[])
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );

    // Replaying the rotated refresh token kills the whole family, including the newest session.
    let replay = a
        .call(
            "POST",
            "/auth/refresh",
            None,
            Some(json!({ "refresh_token": r1 })),
            &[],
        )
        .await;
    assert_eq!(replay.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        a.call("GET", "/auth/me", Some(&access2), None, &[])
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn web_login_uses_httponly_cookie_and_refresh_requires_csrf(pool: PgPool) {
    let a = app(pool);
    admin_token(&a).await;
    let res = a
        .call(
            "POST",
            "/auth/login",
            None,
            Some(json!({ "identifier": ADMIN_EMAIL, "password": ADMIN_PW, "client": "web" })),
            &[],
        )
        .await;
    assert_eq!(res.status, StatusCode::OK);
    assert!(res.body.get("refresh_token").is_none());
    let refresh = res
        .set_cookies
        .iter()
        .find(|c| c.starts_with("elosung_refresh="))
        .unwrap();
    assert!(
        refresh.contains("HttpOnly")
            && refresh.contains("Secure")
            && refresh.contains("SameSite=Strict")
    );
    let csrf = res
        .set_cookies
        .iter()
        .find(|c| c.starts_with("elosung_csrf="))
        .unwrap();

    let cookie_pair = |c: &str| c.split(';').next().unwrap().to_string();
    let cookies = format!("{}; {}", cookie_pair(refresh), cookie_pair(csrf));
    let csrf_value = cookie_pair(csrf).split_once('=').unwrap().1.to_string();

    let no_header = a
        .call("POST", "/auth/refresh", None, None, &[("cookie", &cookies)])
        .await;
    assert_eq!(no_header.status, StatusCode::FORBIDDEN);
    assert_eq!(no_header.body["error"]["code"], "csrf_failed");

    let ok = a
        .call(
            "POST",
            "/auth/refresh",
            None,
            None,
            &[("cookie", &cookies), ("x-csrf-token", &csrf_value)],
        )
        .await;
    assert_eq!(ok.status, StatusCode::OK, "{:?}", ok.body);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn logout_revokes_the_session(pool: PgPool) {
    let a = app(pool);
    admin_token(&a).await;
    let s = a.login(ADMIN_EMAIL, ADMIN_PW).await.body;
    let res = a
        .call(
            "POST",
            "/auth/logout",
            None,
            Some(json!({ "refresh_token": s["refresh_token"] })),
            &[],
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let me = a
        .call("GET", "/auth/me", s["access_token"].as_str(), None, &[])
        .await;
    assert_eq!(me.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn repeated_failed_logins_are_rate_limited(pool: PgPool) {
    let a = app(pool);
    let mut last = StatusCode::OK;
    for _ in 0..11 {
        last = a
            .login("target@example.test", "wrong-password-x")
            .await
            .status;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn successful_logins_do_not_count_toward_the_limit(pool: PgPool) {
    let a = app(pool);
    admin_token(&a).await;
    for _ in 0..15 {
        assert_eq!(a.login(ADMIN_EMAIL, ADMIN_PW).await.status, StatusCode::OK);
    }
    for _ in 0..10 {
        a.login("someone-else@example.test", "wrong-password-x")
            .await;
    }
    assert_eq!(
        a.login(ADMIN_EMAIL, ADMIN_PW).await.status,
        StatusCode::OK,
        "another account's failures from the same address do not block this one"
    );
}

async fn login_from(a: &App, ip: &str, identifier: &str, password: &str) -> StatusCode {
    a.call(
        "POST",
        "/auth/login",
        None,
        Some(serde_json::json!({ "identifier": identifier, "password": password, "client": "mobile" })),
        &[("x-forwarded-for", ip)],
    )
    .await
    .status
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn failures_from_another_address_cannot_lock_the_owner_out(pool: PgPool) {
    let a = app(pool);
    admin_token(&a).await;
    let mut last = StatusCode::OK;
    for _ in 0..11 {
        last = login_from(&a, "203.0.113.9", ADMIN_EMAIL, "wrong-password-x").await;
    }
    assert_eq!(
        last,
        StatusCode::TOO_MANY_REQUESTS,
        "the guessing address is blocked"
    );
    assert_eq!(
        login_from(&a, "198.51.100.1", ADMIN_EMAIL, ADMIN_PW).await,
        StatusCode::OK
    );
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn guessing_from_many_addresses_blocks_new_places_but_not_known_ones(pool: PgPool) {
    let a = app(pool);
    admin_token(&a).await;
    assert_eq!(
        login_from(&a, "198.51.100.1", ADMIN_EMAIL, ADMIN_PW).await,
        StatusCode::OK
    );
    for n in 0..30 {
        let ip = format!("203.0.113.{}", n / 10 + 1);
        login_from(&a, &ip, ADMIN_EMAIL, "wrong-password-x").await;
    }
    assert_eq!(
        login_from(&a, "192.0.2.7", ADMIN_EMAIL, ADMIN_PW).await,
        StatusCode::TOO_MANY_REQUESTS,
        "a new address is refused once the account cap is reached"
    );
    assert_eq!(
        login_from(&a, "198.51.100.1", ADMIN_EMAIL, ADMIN_PW).await,
        StatusCode::OK,
        "the owner's known address still signs in"
    );
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn parallel_failed_logins_cannot_exceed_the_limit(pool: PgPool) {
    let a = app(pool);
    admin_token(&a).await;
    let attempts = (0..20).map(|_| login_from(&a, "203.0.113.50", ADMIN_EMAIL, "wrong-password-x"));
    let results = futures_join_all(attempts).await;
    let wrong = results
        .iter()
        .filter(|s| **s == StatusCode::UNAUTHORIZED)
        .count();
    assert_eq!(
        wrong, 10,
        "only 10 password checks run; the rest are refused"
    );
}

async fn futures_join_all<F: std::future::Future>(
    futures: impl Iterator<Item = F>,
) -> Vec<F::Output> {
    let mut set = Vec::new();
    for f in futures {
        set.push(Box::pin(f));
    }
    let mut out = Vec::new();
    // Polls all attempts together so they overlap inside the handler.
    let mut pending: Vec<_> = set.into_iter().map(Some).collect();
    std::future::poll_fn(|cx| {
        let mut done = true;
        for slot in pending.iter_mut() {
            if let Some(f) = slot {
                match f.as_mut().poll(cx) {
                    std::task::Poll::Ready(v) => {
                        out.push(v);
                        *slot = None;
                    }
                    std::task::Poll::Pending => done = false,
                }
            }
        }
        if done {
            std::task::Poll::Ready(())
        } else {
            std::task::Poll::Pending
        }
    })
    .await;
    out
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn ipv6_addresses_in_one_64_share_the_limit(pool: PgPool) {
    let a = app(pool);
    admin_token(&a).await;
    for n in 0..10 {
        let ip = format!("2001:db8:1:2::{:x}", n + 1);
        login_from(&a, &ip, ADMIN_EMAIL, "wrong-password-x").await;
    }
    assert_eq!(
        login_from(&a, "2001:db8:1:2::ffff", ADMIN_EMAIL, ADMIN_PW).await,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(
        login_from(&a, "2001:db8:1:3::1", ADMIN_EMAIL, ADMIN_PW).await,
        StatusCode::OK
    );
}

// Roles & user administration ------------------------------------------------

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn requests_without_a_token_are_rejected(pool: PgPool) {
    let a = app(pool);
    assert_eq!(
        a.call("GET", "/users", None, None, &[]).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        a.call("GET", "/auth/me", Some("made-up"), None, &[])
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn only_admin_manages_users(pool: PgPool) {
    let a = app(pool);
    let admin = admin_token(&a).await;
    let marketer = staff_token(&a, &admin, "MARKETER", "mkt@example.test", None).await;
    let res = a.call("GET", "/users", Some(&marketer), None, &[]).await;
    assert_eq!(res.status, StatusCode::FORBIDDEN);
    let res = a
        .call(
            "POST",
            "/users",
            Some(&marketer),
            Some(json!({ "role": "ADMIN", "full_name": "X", "email": "x@example.test" })),
            &[],
        )
        .await;
    assert_eq!(res.status, StatusCode::FORBIDDEN);
    let list = a.call("GET", "/users", Some(&admin), None, &[]).await;
    assert_eq!(list.body["total"], 2);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn store_managers_need_a_store_and_several_can_share_it(pool: PgPool) {
    let a = app(pool.clone());
    let admin = admin_token(&a).await;
    let res = a
        .call(
            "POST",
            "/users",
            Some(&admin),
            Some(json!({ "role": "STORE_MANAGER", "full_name": "M", "email": "m0@example.test" })),
            &[],
        )
        .await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(res.body["error"]["field"], "store_id");

    let store = branch_store(&pool).await;
    let m1 = staff_token(&a, &admin, "STORE_MANAGER", "m1@example.test", Some(store)).await;
    staff_token(&a, &admin, "STORE_MANAGER", "m2@example.test", Some(store)).await;
    let me = a.call("GET", "/auth/me", Some(&m1), None, &[]).await;
    assert_eq!(me.body["store_id"], store.to_string());
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn duplicate_email_is_a_conflict(pool: PgPool) {
    let a = app(pool);
    let admin = admin_token(&a).await;
    let res = a
        .call(
            "POST",
            "/users",
            Some(&admin),
            Some(json!({ "role": "MARKETER", "full_name": "M", "email": "ADMIN@example.test" })),
            &[],
        )
        .await;
    assert_eq!(res.status, StatusCode::CONFLICT);
    assert_eq!(res.body["error"]["code"], "duplicate");
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn deactivating_a_user_ends_their_sessions(pool: PgPool) {
    let a = app(pool);
    let admin = admin_token(&a).await;
    let mkt = staff_token(&a, &admin, "MARKETER", "mkt@example.test", None).await;
    let id = a.call("GET", "/auth/me", Some(&mkt), None, &[]).await.body["id"]
        .as_str()
        .unwrap()
        .to_string();
    let res = a
        .call(
            "PATCH",
            &format!("/users/{id}"),
            Some(&admin),
            Some(json!({ "is_active": false })),
            &[],
        )
        .await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(
        a.call("GET", "/auth/me", Some(&mkt), None, &[])
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn audit_log_records_the_acting_admin(pool: PgPool) {
    let a = app(pool.clone());
    let admin = admin_token(&a).await;
    let admin_id = a
        .call("GET", "/auth/me", Some(&admin), None, &[])
        .await
        .body["id"]
        .as_str()
        .unwrap()
        .to_string();
    let created = a
        .call(
            "POST",
            "/users",
            Some(&admin),
            Some(json!({ "role": "MARKETER", "full_name": "M", "email": "m@example.test" })),
            &[],
        )
        .await;
    let new_id = created.body["id"].as_str().unwrap().to_string();
    let actor: Option<Uuid> = sqlx::query_scalar(
        "SELECT actor_id FROM audit_log WHERE table_name='users' AND action='INSERT' AND row_id=$1",
    )
    .bind(&new_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(actor.map(|u| u.to_string()), Some(admin_id));
}

// Password reset & preferences -----------------------------------------------

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn password_reset_flow_revokes_old_sessions(pool: PgPool) {
    let a = app(pool);
    let old_access = admin_token(&a).await;

    let unknown = a
        .call(
            "POST",
            "/auth/password-reset/request",
            None,
            Some(json!({ "email": "nobody@example.test" })),
            &[],
        )
        .await;
    assert_eq!(unknown.status, StatusCode::ACCEPTED);
    let res = a
        .call(
            "POST",
            "/auth/password-reset/request",
            None,
            Some(json!({ "email": ADMIN_EMAIL })),
            &[],
        )
        .await;
    assert_eq!(res.status, StatusCode::ACCEPTED);
    assert!(a.emails_to("nobody@example.test").await.is_empty());

    let mail = a.emails_to(ADMIN_EMAIL).await;
    let new_pw = "harbor-maple93-stone";
    let res = a
        .call(
            "POST",
            "/auth/password-reset/confirm",
            None,
            Some(json!({ "token": token_from_link(&mail[0].text), "password": new_pw })),
            &[],
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    assert_eq!(
        a.call("GET", "/auth/me", Some(&old_access), None, &[])
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        a.login(ADMIN_EMAIL, ADMIN_PW).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(a.login(ADMIN_EMAIL, new_pw).await.status, StatusCode::OK);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn activation_email_uses_preferred_language(pool: PgPool) {
    let a = app(pool);
    let admin = admin_token(&a).await;
    a.call("POST", "/users", Some(&admin), Some(json!({ "role": "MARKETER", "full_name": "M", "email": "rw@example.test", "preferred_language": "rw" })), &[]).await;
    let mail = a.emails_to("rw@example.test").await;
    assert!(mail[0].subject.contains("Emeza"), "{}", mail[0].subject);
    assert!(
        mail[0]
            .text
            .contains("https://app.example.test/activate?token=")
    );
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn language_preference_is_saved(pool: PgPool) {
    let a = app(pool);
    let admin = admin_token(&a).await;
    let res = a
        .call(
            "PUT",
            "/auth/me/preferences",
            Some(&admin),
            Some(json!({ "preferred_language": "rw" })),
            &[],
        )
        .await;
    assert_eq!(res.body["preferred_language"], "rw");
    let bad = a
        .call(
            "PUT",
            "/auth/me/preferences",
            Some(&admin),
            Some(json!({ "preferred_language": "fr" })),
            &[],
        )
        .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn link_account_names_the_account_without_using_the_link(pool: PgPool) {
    let a = app(pool);
    let link = users::bootstrap_admin(&a.state, ADMIN_EMAIL, "First")
        .await
        .unwrap();
    let token = token_from_link(&link);
    let ask = |purpose: &'static str| {
        let (a, token) = (&a, token.clone());
        async move {
            a.call(
                "POST",
                "/auth/link-account",
                None,
                Some(json!({ "token": token, "purpose": purpose })),
                &[],
            )
            .await
        }
    };
    let res = ask("activate").await;
    assert_eq!(res.status, StatusCode::OK, "{:?}", res.body);
    assert_eq!(res.body["account"], ADMIN_EMAIL);
    assert_eq!(ask("reset").await.body["error"]["code"], "token_invalid");
    assert_eq!(ask("other").await.body["error"]["code"], "invalid_purpose");

    let set = a
        .call(
            "POST",
            "/auth/activate",
            None,
            Some(json!({ "token": token, "password": ADMIN_PW })),
            &[],
        )
        .await;
    assert_eq!(
        set.status,
        StatusCode::NO_CONTENT,
        "the lookup must not use up the link"
    );
    assert_eq!(ask("activate").await.body["error"]["code"], "token_invalid");
}
