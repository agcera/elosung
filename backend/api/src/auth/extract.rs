use std::net::SocketAddr;

use axum::{
    extract::{ConnectInfo, FromRef, FromRequestParts},
    http::{Extensions, HeaderMap, header, request::Parts},
};
use serde::Serialize;
use uuid::Uuid;

use super::tokens;
use crate::{
    AppState,
    activity::SignedInUser,
    db::RequestContext,
    error::{ApiError, ApiResult},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type, Serialize, serde::Deserialize)]
#[sqlx(type_name = "user_role", rename_all = "SCREAMING_SNAKE_CASE")]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Role {
    Admin,
    StoreManager,
    Marketer,
    Customer,
}

/// The authenticated caller. Identity and store scope always come from the session, never the request body.
#[derive(Clone, Debug)]
pub struct AuthUser {
    pub id: Uuid,
    pub role: Role,
    pub store_id: Option<Uuid>,
    pub ctx: RequestContext,
}

impl AuthUser {
    pub fn require(&self, roles: &[Role]) -> ApiResult<()> {
        if roles.contains(&self.role) {
            Ok(())
        } else {
            Err(ApiError::Forbidden)
        }
    }

    pub fn is_admin(&self) -> bool {
        self.role == Role::Admin
    }

    /// The store a stock query may look at: managers are pinned to their own store,
    /// admins may pick any store or none (all stores).
    pub fn store_filter(&self, requested: Option<Uuid>) -> ApiResult<Option<Uuid>> {
        match self.role {
            Role::Admin => Ok(requested),
            Role::StoreManager => match (requested, self.store_id) {
                (Some(r), Some(own)) if r != own => Err(ApiError::Forbidden),
                (_, own) => Ok(own),
            },
            _ => Err(ApiError::Forbidden),
        }
    }
}

/// Request metadata for auditing, available with or without authentication.
pub struct Ctx(pub RequestContext);

pub(crate) fn client_ip(
    headers: &HeaderMap,
    extensions: &Extensions,
    trust_proxy: bool,
) -> Option<String> {
    if trust_proxy
        && let Some(ip) = headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(',').next())
            .map(str::trim)
            .filter(|v| v.parse::<std::net::IpAddr>().is_ok())
    {
        return Some(ip.to_string());
    }
    extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(addr)| addr.ip().to_string())
}

fn context(parts: &Parts, trust_proxy: bool) -> RequestContext {
    RequestContext {
        actor_id: None,
        ip: client_ip(&parts.headers, &parts.extensions, trust_proxy),
        user_agent: parts
            .headers
            .get(header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.chars().take(256).collect()),
        request_id: Uuid::now_v7().to_string(),
    }
}

impl<S> FromRequestParts<S> for Ctx
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app = AppState::from_ref(state);
        Ok(Ctx(context(parts, app.config.trust_proxy)))
    }
}

impl<S> FromRequestParts<S> for AuthUser
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app = AppState::from_ref(state);
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .ok_or(ApiError::Unauthenticated)?;

        let row: Option<(Uuid, Role, Option<Uuid>)> = sqlx::query_as(
            "SELECT u.id, u.role, u.store_id
               FROM auth_sessions s JOIN users u ON u.id = s.user_id
              WHERE s.access_token_hash = $1
                AND s.revoked_at IS NULL
                AND s.access_expires_at > now()
                AND u.is_active AND u.login_enabled",
        )
        .bind(tokens::hash(token))
        .fetch_optional(&app.db)
        .await?;

        let (id, role, store_id) = row.ok_or(ApiError::Unauthenticated)?;
        if let Some(SignedInUser(slot)) = parts.extensions.get() {
            let _ = slot.set(id);
        }
        let mut ctx = context(parts, app.config.trust_proxy);
        ctx.actor_id = Some(id);
        Ok(AuthUser {
            id,
            role,
            store_id,
            ctx,
        })
    }
}
