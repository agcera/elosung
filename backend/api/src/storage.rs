//! Private object storage for product images, attachments and archived PDFs.
//! Objects are never public: the API reads them back after its own permission checks.

use std::sync::Arc;

use anyhow::Context;
use bytes::Bytes;
use object_store::{
    ObjectStore, ObjectStoreExt, aws::AmazonS3Builder, memory::InMemory, path::Path,
};

use crate::error::{ApiError, ApiResult};

pub type Store = Arc<dyn ObjectStore>;

#[derive(Clone)]
pub struct StorageConfig {
    pub endpoint: String,
    pub bucket: String,
    pub access_key_id: String,
    pub secret_access_key: String,
    pub region: String,
}

impl std::fmt::Debug for StorageConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StorageConfig")
            .field("endpoint", &self.endpoint)
            .field("bucket", &self.bucket)
            .field("region", &self.region)
            .finish_non_exhaustive()
    }
}

pub fn connect(c: &StorageConfig) -> anyhow::Result<Store> {
    let store = AmazonS3Builder::new()
        .with_endpoint(&c.endpoint)
        .with_bucket_name(&c.bucket)
        .with_access_key_id(&c.access_key_id)
        .with_secret_access_key(&c.secret_access_key)
        .with_region(&c.region)
        .with_allow_http(c.endpoint.starts_with("http://"))
        .with_virtual_hosted_style_request(false)
        .build()
        .context("object storage settings are invalid")?;
    Ok(Arc::new(store))
}

/// In-process store for tests.
pub fn memory() -> Store {
    Arc::new(InMemory::new())
}

fn path(key: &str) -> ApiResult<Path> {
    Path::parse(key).map_err(|e| ApiError::Internal(anyhow::anyhow!("bad object key {key}: {e}")))
}

pub async fn put(store: &Store, key: &str, bytes: Bytes) -> ApiResult<()> {
    store
        .put(&path(key)?, bytes.into())
        .await
        .with_context(|| format!("storing object {key}"))?;
    Ok(())
}

pub async fn get(store: &Store, key: &str) -> ApiResult<Bytes> {
    let result = store
        .get(&path(key)?)
        .await
        .with_context(|| format!("reading object {key}"))?;
    Ok(result
        .bytes()
        .await
        .with_context(|| format!("reading object {key}"))?)
}

/// Removes an object that no row points to any more; failures are logged, not returned.
pub async fn delete_quietly(store: &Store, key: &str) {
    match path(key) {
        Ok(p) => {
            if let Err(e) = store.delete(&p).await {
                tracing::warn!(key, error = %e, "could not delete stored object");
            }
        }
        Err(e) => tracing::warn!(key, error = %e, "could not delete stored object"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stores_and_reads_back() {
        let s = memory();
        put(&s, "products/a/b", Bytes::from_static(b"x"))
            .await
            .unwrap();
        assert_eq!(
            get(&s, "products/a/b").await.unwrap(),
            Bytes::from_static(b"x")
        );
        delete_quietly(&s, "products/a/b").await;
        assert!(get(&s, "products/a/b").await.is_err());
    }

    /// Against a real S3-compatible server: `STORAGE_*` set as for the API, then
    /// `cargo test storage::tests::live -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn live_round_trip() {
        let env = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} is required"));
        let s = connect(&StorageConfig {
            endpoint: env("STORAGE_ENDPOINT"),
            bucket: env("STORAGE_BUCKET"),
            access_key_id: env("STORAGE_ACCESS_KEY_ID"),
            secret_access_key: env("STORAGE_SECRET_ACCESS_KEY"),
            region: std::env::var("STORAGE_REGION").unwrap_or_else(|_| "auto".into()),
        })
        .unwrap();
        let key = format!("live-check/{}", uuid::Uuid::now_v7());
        put(&s, &key, Bytes::from_static(b"round trip"))
            .await
            .unwrap();
        assert_eq!(
            get(&s, &key).await.unwrap(),
            Bytes::from_static(b"round trip")
        );
        delete_quietly(&s, &key).await;
        assert!(get(&s, &key).await.is_err());
    }

    #[test]
    fn settings_debug_hides_the_secret() {
        let c = StorageConfig {
            endpoint: "http://localhost:8333".into(),
            bucket: "b".into(),
            access_key_id: "key-id".into(),
            secret_access_key: "very-secret".into(),
            region: "auto".into(),
        };
        let shown = format!("{c:?}");
        assert!(!shown.contains("very-secret") && !shown.contains("key-id"));
    }
}
