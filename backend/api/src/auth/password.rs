use anyhow::anyhow;
use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};

use crate::error::{ApiError, ApiResult};

pub const MIN_LEN: usize = 10;
pub const MAX_LEN: usize = 128;

pub fn validate(password: &str) -> ApiResult<()> {
    let len = password.chars().count();
    if len < MIN_LEN {
        return Err(ApiError::validation(
            "password_too_short",
            "password",
            format!("password must be at least {MIN_LEN} characters"),
        ));
    }
    if len > MAX_LEN {
        return Err(ApiError::validation(
            "password_too_long",
            "password",
            format!("password must be at most {MAX_LEN} characters"),
        ));
    }
    if password.trim().is_empty() {
        return Err(ApiError::validation(
            "password_blank",
            "password",
            "password cannot be blank",
        ));
    }
    Ok(())
}

/// Argon2id with the crate's default parameters; runs off the async executor.
pub async fn hash(password: String) -> ApiResult<String> {
    tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(password.as_bytes())
            .map(|h| h.to_string())
            .map_err(|e| anyhow!("password hashing failed: {e}"))
    })
    .await
    .map_err(|e| anyhow!(e))?
    .map_err(ApiError::Internal)
}

pub async fn verify(password: String, stored: String) -> ApiResult<bool> {
    tokio::task::spawn_blocking(move || {
        let parsed = PasswordHash::new(&stored).map_err(|e| anyhow!("stored hash invalid: {e}"))?;
        Ok::<bool, anyhow::Error>(
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok(),
        )
    })
    .await
    .map_err(|e| anyhow!(e))?
    .map_err(ApiError::Internal)
}

/// A fixed Argon2id hash used to spend comparable time when the user does not exist.
pub async fn burn_time(password: String) {
    static DUMMY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let stored = match DUMMY.get() {
        Some(h) => h.clone(),
        None => match hash("timing-equaliser-password".into()).await {
            Ok(h) => DUMMY.get_or_init(|| h).clone(),
            Err(_) => return,
        },
    };
    let _ = verify(password, stored).await;
}
