use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, anyhow};
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Mailbox, header::ContentType},
    transport::smtp::authentication::Credentials,
};
use serde_json::json;

use crate::config::{EmailConfig, SmtpTls};

#[derive(Clone, Debug)]
pub struct OutgoingEmail {
    pub to: String,
    pub subject: String,
    pub text: String,
}

/// Builds the From mailbox from its parts so display names with commas
/// (such as "E,Losung Ltd") are quoted instead of breaking the address.
fn sender(name: &str, address: &str) -> Result<Mailbox> {
    let address = address
        .parse()
        .context("EMAIL_FROM is not a valid address")?;
    Ok(Mailbox::new(Some(name.to_string()), address))
}

/// Transactional email sender selected by EMAIL_PROVIDER.
#[derive(Clone)]
pub enum Mailer {
    Brevo {
        client: reqwest::Client,
        api_key: String,
        from: String,
        from_name: String,
    },
    Smtp {
        transport: AsyncSmtpTransport<Tokio1Executor>,
        from: Mailbox,
    },
    /// Keeps messages in memory instead of sending; for automated tests only.
    Memory(Arc<Mutex<Vec<OutgoingEmail>>>),
}

const BREVO_URL: &str = "https://api.brevo.com/v3/smtp/email";

impl Mailer {
    pub fn from_config(cfg: &EmailConfig, from: &str, from_name: &str) -> Result<Self> {
        Ok(match cfg {
            EmailConfig::Brevo { api_key } => Self::Brevo {
                client: reqwest::Client::new(),
                api_key: api_key.clone(),
                from: from.to_string(),
                from_name: from_name.to_string(),
            },
            EmailConfig::Smtp {
                host,
                port,
                tls,
                username,
                password,
            } => {
                let mut builder = match tls {
                    SmtpTls::StartTls => {
                        AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(host)?
                    }
                    SmtpTls::Tls => AsyncSmtpTransport::<Tokio1Executor>::relay(host)?,
                    SmtpTls::None => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host),
                }
                .port(*port);
                if let (Some(u), Some(p)) = (username, password) {
                    builder = builder.credentials(Credentials::new(u.clone(), p.clone()));
                }
                Self::Smtp {
                    transport: builder.build(),
                    from: sender(from_name, from)?,
                }
            }
        })
    }

    pub fn memory() -> (Self, Arc<Mutex<Vec<OutgoingEmail>>>) {
        let store = Arc::new(Mutex::new(Vec::new()));
        (Self::Memory(store.clone()), store)
    }

    pub async fn send(&self, email: OutgoingEmail) -> Result<()> {
        match self {
            Self::Brevo {
                client,
                api_key,
                from,
                from_name,
            } => {
                let res = client
                    .post(BREVO_URL)
                    .header("api-key", api_key)
                    .json(&json!({
                        "sender": { "name": from_name, "email": from },
                        "to": [{ "email": email.to }],
                        "subject": email.subject,
                        "textContent": email.text,
                    }))
                    .send()
                    .await
                    .context("brevo request failed")?;
                let status = res.status();
                let body: serde_json::Value = res.json().await.unwrap_or_default();
                if !status.is_success() {
                    return Err(anyhow!("brevo rejected email: {status} {}", body["code"]));
                }
                tracing::info!(message_id = %body["messageId"], "email sent via brevo");
                Ok(())
            }
            Self::Smtp { transport, from } => {
                let msg = Message::builder()
                    .from(from.clone())
                    .to(email.to.parse().context("invalid recipient address")?)
                    .subject(email.subject)
                    .header(ContentType::TEXT_PLAIN)
                    .body(email.text)?;
                transport.send(msg).await.context("smtp send failed")?;
                tracing::info!("email sent via smtp");
                Ok(())
            }
            Self::Memory(store) => {
                store.lock().unwrap_or_else(|e| e.into_inner()).push(email);
                Ok(())
            }
        }
    }
}

/// Email bodies in the recipient's language. Kinyarwanda text needs native-speaker review.
pub mod templates {
    use super::OutgoingEmail;

    pub fn activation(to: &str, lang: &str, link: &str) -> OutgoingEmail {
        let (subject, text) = match lang {
            "rw" => (
                "Emeza konti yawe — E,Losung Ltd",
                format!(
                    "Muraho,\n\nKanda kuri iyi link kugira ngo wemeze email yawe kandi ushyireho ijambo ry'ibanga:\n{link}\n\nIyi link izarangira mu masaha 48. Niba utabisabye, irengagize ubu butumwa.\n\nE,Losung Ltd"
                ),
            ),
            _ => (
                "Activate your account — E,Losung Ltd",
                format!(
                    "Hello,\n\nOpen this link to confirm your email and set your password:\n{link}\n\nThe link expires in 48 hours. If you did not expect this email, you can ignore it.\n\nE,Losung Ltd"
                ),
            ),
        };
        OutgoingEmail {
            to: to.into(),
            subject: subject.into(),
            text,
        }
    }

    pub fn password_reset(to: &str, lang: &str, link: &str) -> OutgoingEmail {
        let (subject, text) = match lang {
            "rw" => (
                "Guhindura ijambo ry'ibanga — E,Losung Ltd",
                format!(
                    "Muraho,\n\nKanda kuri iyi link kugira ngo uhindure ijambo ry'ibanga:\n{link}\n\nIyi link izarangira mu isaha 1. Niba utabisabye, irengagize ubu butumwa.\n\nE,Losung Ltd"
                ),
            ),
            _ => (
                "Reset your password — E,Losung Ltd",
                format!(
                    "Hello,\n\nOpen this link to choose a new password:\n{link}\n\nThe link expires in 1 hour. If you did not request this, you can ignore this email.\n\nE,Losung Ltd"
                ),
            ),
        };
        OutgoingEmail {
            to: to.into(),
            subject: subject.into(),
            text,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sender_name_with_comma_is_quoted() {
        let m = sender("E,Losung Ltd", "no-reply@example.com").unwrap();
        assert_eq!(m.to_string(), "\"E,Losung Ltd\" <no-reply@example.com>");
        assert!(sender("E,Losung Ltd", "not an address").is_err());
    }
}
