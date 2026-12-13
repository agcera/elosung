use anyhow::{Context, Result, bail};

use crate::storage::StorageConfig;

#[derive(Clone)]
pub enum EmailConfig {
    Brevo {
        api_key: String,
    },
    Smtp {
        host: String,
        port: u16,
        tls: SmtpTls,
        username: Option<String>,
        password: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmtpTls {
    StartTls,
    Tls,
    None,
}

#[derive(Clone)]
pub struct Config {
    pub database_url: String,
    /// Schema-owner connection, used only when `run_migrations` is set.
    pub migration_database_url: Option<String>,
    pub bind_addr: String,
    pub run_migrations: bool,
    /// Public URL of the web app; used in emailed links.
    pub app_base_url: String,
    pub cookie_secure: bool,
    /// Take the client IP from X-Forwarded-For (only behind the Caddy proxy).
    pub trust_proxy: bool,
    pub cors_origins: Vec<String>,
    pub email: EmailConfig,
    pub email_from: String,
    pub email_from_name: String,
    pub storage: StorageConfig,
}

const HIDDEN: &str = "<hidden>";

impl std::fmt::Debug for EmailConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Brevo { .. } => f.debug_struct("Brevo").field("api_key", &HIDDEN).finish(),
            Self::Smtp {
                host,
                port,
                tls,
                username,
                password,
            } => f
                .debug_struct("Smtp")
                .field("host", host)
                .field("port", port)
                .field("tls", tls)
                .field("username", username)
                .field("password", &password.as_ref().map(|_| HIDDEN))
                .finish(),
        }
    }
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("database_url", &HIDDEN)
            .field(
                "migration_database_url",
                &self.migration_database_url.as_ref().map(|_| HIDDEN),
            )
            .field("bind_addr", &self.bind_addr)
            .field("run_migrations", &self.run_migrations)
            .field("app_base_url", &self.app_base_url)
            .field("cookie_secure", &self.cookie_secure)
            .field("trust_proxy", &self.trust_proxy)
            .field("cors_origins", &self.cors_origins)
            .field("email", &self.email)
            .field("email_from", &self.email_from)
            .field("email_from_name", &self.email_from_name)
            .field("storage", &self.storage)
            .finish()
    }
}

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

fn flag(name: &str, default: bool) -> bool {
    var(name)
        .map(|v| v == "true" || v == "1")
        .unwrap_or(default)
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let run_migrations = flag("RUN_MIGRATIONS", false);
        let migration_database_url = var("MIGRATION_DATABASE_URL");
        if run_migrations && migration_database_url.is_none() {
            bail!("RUN_MIGRATIONS requires MIGRATION_DATABASE_URL");
        }
        Ok(Self {
            database_url: var("DATABASE_URL").context("DATABASE_URL is required")?,
            migration_database_url,
            bind_addr: var("BIND_ADDR").unwrap_or_else(|| "0.0.0.0:8080".into()),
            run_migrations,
            app_base_url: var("APP_BASE_URL").context("APP_BASE_URL is required")?,
            cookie_secure: flag("COOKIE_SECURE", true),
            trust_proxy: flag("TRUST_PROXY", false),
            cors_origins: var("CORS_ORIGINS")
                .map(|v| v.split(',').map(|s| s.trim().to_string()).collect())
                .unwrap_or_default(),
            email: email_from(var)?,
            email_from: var("EMAIL_FROM").context("EMAIL_FROM is required")?,
            email_from_name: var("EMAIL_FROM_NAME").unwrap_or_else(|| "E,Losung Ltd".into()),
            storage: StorageConfig {
                endpoint: var("STORAGE_ENDPOINT").context("STORAGE_ENDPOINT is required")?,
                bucket: var("STORAGE_BUCKET").context("STORAGE_BUCKET is required")?,
                access_key_id: var("STORAGE_ACCESS_KEY_ID")
                    .context("STORAGE_ACCESS_KEY_ID is required")?,
                secret_access_key: var("STORAGE_SECRET_ACCESS_KEY")
                    .context("STORAGE_SECRET_ACCESS_KEY is required")?,
                region: var("STORAGE_REGION").unwrap_or_else(|| "auto".into()),
            },
        })
    }
}

fn email_from(var: impl Fn(&str) -> Option<String>) -> Result<EmailConfig> {
    match var("EMAIL_PROVIDER").as_deref() {
        Some("brevo") => Ok(EmailConfig::Brevo {
            api_key: var("BREVO_API_KEY")
                .context("BREVO_API_KEY is required for EMAIL_PROVIDER=brevo")?,
        }),
        Some("smtp") => Ok(EmailConfig::Smtp {
            host: var("SMTP_HOST").context("SMTP_HOST is required for EMAIL_PROVIDER=smtp")?,
            port: var("SMTP_PORT")
                .context("SMTP_PORT is required for EMAIL_PROVIDER=smtp")?
                .parse()
                .context("SMTP_PORT must be a port number")?,
            tls: match var("SMTP_TLS").as_deref().unwrap_or("starttls") {
                "starttls" => SmtpTls::StartTls,
                "tls" => SmtpTls::Tls,
                "none" => SmtpTls::None,
                other => bail!("SMTP_TLS must be starttls, tls or none (got {other})"),
            },
            username: var("SMTP_USERNAME"),
            password: var("SMTP_PASSWORD"),
        }),
        Some(other) => bail!("EMAIL_PROVIDER must be brevo or smtp (got {other})"),
        None => bail!("EMAIL_PROVIDER is required (brevo or smtp)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn email(pairs: &[(&str, &str)]) -> Result<EmailConfig> {
        email_from(|k| {
            pairs
                .iter()
                .find(|(name, _)| *name == k)
                .map(|(_, v)| v.to_string())
        })
    }

    #[test]
    fn debug_output_hides_secrets() {
        let cfg = Config {
            database_url: "postgres://app:db-secret@h/db".into(),
            migration_database_url: Some("postgres://o:owner-secret@h/db".into()),
            bind_addr: "x".into(),
            run_migrations: true,
            app_base_url: "x".into(),
            cookie_secure: true,
            trust_proxy: false,
            cors_origins: vec![],
            email: EmailConfig::Smtp {
                host: "h".into(),
                port: 1,
                tls: SmtpTls::None,
                username: Some("u".into()),
                password: Some("smtp-secret".into()),
            },
            email_from: "x".into(),
            email_from_name: "x".into(),
            storage: StorageConfig {
                endpoint: "e".into(),
                bucket: "b".into(),
                access_key_id: "key-secret".into(),
                secret_access_key: "storage-secret".into(),
                region: "auto".into(),
            },
        };
        let out = format!(
            "{cfg:?} {:?}",
            EmailConfig::Brevo {
                api_key: "brevo-secret".into()
            }
        );
        for secret in [
            "db-secret",
            "owner-secret",
            "smtp-secret",
            "key-secret",
            "storage-secret",
            "brevo-secret",
        ] {
            assert!(!out.contains(secret), "{secret} leaked: {out}");
        }
    }

    #[test]
    fn brevo_needs_an_api_key() {
        let cfg = email(&[("EMAIL_PROVIDER", "brevo"), ("BREVO_API_KEY", "k")]).unwrap();
        assert!(matches!(cfg, EmailConfig::Brevo { api_key } if api_key == "k"));
        let err = email(&[("EMAIL_PROVIDER", "brevo")]).unwrap_err();
        assert!(err.to_string().contains("BREVO_API_KEY"));
    }

    #[test]
    fn smtp_reads_host_port_and_tls() {
        let cfg = email(&[
            ("EMAIL_PROVIDER", "smtp"),
            ("SMTP_HOST", "smtp.gmail.com"),
            ("SMTP_PORT", "587"),
            ("SMTP_USERNAME", "u"),
            ("SMTP_PASSWORD", "p"),
        ])
        .unwrap();
        match cfg {
            EmailConfig::Smtp {
                host,
                port,
                tls,
                username,
                password,
            } => {
                assert_eq!(
                    (host.as_str(), port, tls),
                    ("smtp.gmail.com", 587, SmtpTls::StartTls)
                );
                assert_eq!(
                    (username.as_deref(), password.as_deref()),
                    (Some("u"), Some("p"))
                );
            }
            other => panic!("expected smtp, got {other:?}"),
        }
        let tls = email(&[
            ("EMAIL_PROVIDER", "smtp"),
            ("SMTP_HOST", "h"),
            ("SMTP_PORT", "465"),
            ("SMTP_TLS", "tls"),
        ])
        .unwrap();
        assert!(matches!(
            tls,
            EmailConfig::Smtp {
                tls: SmtpTls::Tls,
                ..
            }
        ));
    }

    #[test]
    fn invalid_email_settings_are_rejected() {
        for (pairs, needle) in [
            (vec![], "EMAIL_PROVIDER is required"),
            (
                vec![("EMAIL_PROVIDER", "sendgrid")],
                "must be brevo or smtp",
            ),
            (
                vec![("EMAIL_PROVIDER", "smtp"), ("SMTP_PORT", "25")],
                "SMTP_HOST",
            ),
            (
                vec![
                    ("EMAIL_PROVIDER", "smtp"),
                    ("SMTP_HOST", "h"),
                    ("SMTP_PORT", "x"),
                ],
                "port number",
            ),
            (
                vec![
                    ("EMAIL_PROVIDER", "smtp"),
                    ("SMTP_HOST", "h"),
                    ("SMTP_PORT", "25"),
                    ("SMTP_TLS", "ssl"),
                ],
                "SMTP_TLS",
            ),
        ] {
            let err = format!("{:#}", email(&pairs).unwrap_err());
            assert!(err.contains(needle), "{err}");
        }
    }
}
