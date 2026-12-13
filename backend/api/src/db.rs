use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

/// Who is acting, attached to every transaction so database audit triggers can record it.
#[derive(Clone, Debug, Default)]
pub struct RequestContext {
    pub actor_id: Option<Uuid>,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub request_id: String,
}

pub async fn begin(
    pool: &PgPool,
    ctx: &RequestContext,
) -> sqlx::Result<Transaction<'static, Postgres>> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "SELECT set_config('app.actor_id', $1, true),
                set_config('app.ip', $2, true),
                set_config('app.request_id', $3, true)",
    )
    .bind(ctx.actor_id.map(|id| id.to_string()).unwrap_or_default())
    .bind(ctx.ip.clone().unwrap_or_default())
    .bind(&ctx.request_id)
    .execute(&mut *tx)
    .await?;
    Ok(tx)
}
