use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::config::{EmailConfig, SmtpConfig, SmtpTls};
use anyhow::{Context, Result, bail};
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Attachment, Mailbox, MultiPart, SinglePart, header::ContentType},
    transport::smtp::authentication::Credentials,
};
use serde_json::{Value, json};

#[derive(Clone, Debug, Default)]
pub struct OutgoingEmail {
    pub to: String,
    pub subject: String,
    pub text: String,
    pub attachments: Vec<EmailAttachment>,
}

#[derive(Clone, Debug)]
pub struct EmailAttachment {
    pub file_name: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// Builds the From mailbox from its parts so display names with commas
/// (such as "E,Losung Ltd") are quoted instead of breaking the address.
fn sender(name: &str, address: &str) -> Result<Mailbox> {
    let address = address
        .parse()
        .context("EMAIL_FROM is not a valid address")?;
    Ok(Mailbox::new(Some(name.to_string()), address))
}

pub const MAILJET_URL: &str = "https://api.mailjet.com/v3.1/send";

/// Transactional email sender selected by EMAIL_PROVIDER.
#[derive(Clone)]
pub enum Mailer {
    Mailjet {
        client: reqwest::Client,
        url: String,
        api_key: String,
        secret_key: String,
        from: String,
        from_name: String,
    },
    Smtp {
        transport: Box<AsyncSmtpTransport<Tokio1Executor>>,
        from: Mailbox,
    },
    /// Keeps messages in memory instead of sending; for automated tests only.
    Memory(Arc<Mutex<Vec<OutgoingEmail>>>),
}

/// Request body for Mailjet Send API v3.1: one plain-text message, with any attachments.
fn mailjet_body(from: &str, from_name: &str, email: &OutgoingEmail) -> Value {
    use base64::Engine;
    let mut message = json!({
        "From": { "Email": from, "Name": from_name },
        "To": [{ "Email": email.to }],
        "Subject": email.subject,
        "TextPart": email.text,
    });
    if !email.attachments.is_empty() {
        message["Attachments"] = email
            .attachments
            .iter()
            .map(|a| {
                json!({
                    "ContentType": a.content_type,
                    "Filename": a.file_name,
                    "Base64Content": base64::engine::general_purpose::STANDARD.encode(&a.bytes),
                })
            })
            .collect();
    }
    json!({ "Messages": [message] })
}

/// Ok with the message id when Mailjet accepted the message, else the reason it gave.
fn mailjet_result(status: reqwest::StatusCode, body: &Value) -> Result<String> {
    let message = &body["Messages"][0];
    if status.is_success() && message["Status"] == "success" {
        return Ok(message["To"][0]["MessageUUID"]
            .as_str()
            .unwrap_or_default()
            .to_string());
    }
    let reason = message["Errors"][0]["ErrorMessage"]
        .as_str()
        .or_else(|| body["ErrorMessage"].as_str())
        .unwrap_or("no reason given");
    bail!("mailjet rejected email: {status} {reason}")
}

impl Mailer {
    pub fn from_config(cfg: &EmailConfig, from: &str, from_name: &str) -> Result<Self> {
        Ok(match cfg {
            EmailConfig::Mailjet {
                api_key,
                secret_key,
            } => {
                sender(from_name, from)?;
                Self::Mailjet {
                    client: reqwest::Client::builder()
                        .timeout(Duration::from_secs(20))
                        .build()?,
                    url: MAILJET_URL.to_string(),
                    api_key: api_key.clone(),
                    secret_key: secret_key.clone(),
                    from: from.to_string(),
                    from_name: from_name.to_string(),
                }
            }
            EmailConfig::Smtp(SmtpConfig {
                host,
                port,
                tls,
                username,
                password,
            }) => {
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
                    transport: Box::new(builder.build()),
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
            Self::Mailjet {
                client,
                url,
                api_key,
                secret_key,
                from,
                from_name,
            } => {
                let res = client
                    .post(url)
                    .basic_auth(api_key, Some(secret_key))
                    .json(&mailjet_body(from, from_name, &email))
                    .send()
                    .await
                    .context("mailjet request failed")?;
                let status = res.status();
                let body: Value = res.json().await.unwrap_or_default();
                let id = mailjet_result(status, &body)?;
                tracing::info!(message_id = %id, "email sent via mailjet");
                Ok(())
            }
            Self::Smtp { transport, from } => {
                let builder = Message::builder()
                    .from(from.clone())
                    .to(email.to.parse().context("invalid recipient address")?)
                    .subject(email.subject);
                let msg = if email.attachments.is_empty() {
                    builder.header(ContentType::TEXT_PLAIN).body(email.text)?
                } else {
                    let mut parts = MultiPart::mixed().singlepart(SinglePart::plain(email.text));
                    for a in email.attachments {
                        let kind = ContentType::parse(&a.content_type)
                            .context("invalid attachment type")?;
                        parts = parts.singlepart(Attachment::new(a.file_name).body(a.bytes, kind));
                    }
                    builder.multipart(parts)?
                };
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
    use chrono::NaiveDate;

    use super::{EmailAttachment, OutgoingEmail};
    use crate::{debts::ReminderLine, pdf::money};

    fn when(lang: &str, due: NaiveDate, today: NaiveDate) -> String {
        let date = due.format("%d/%m/%Y");
        match (lang, (due - today).num_days()) {
            ("rw", 0) => format!("{date} (uyu munsi)"),
            ("rw", d) if d < 0 => format!("{date} (hashize iminsi {})", -d),
            ("rw", _) => date.to_string(),
            (_, 0) => format!("{date} (today)"),
            (_, d) if d < 0 => format!("{date} ({} days late)", -d),
            _ => date.to_string(),
        }
    }

    /// To a customer: which of their invoices are due.
    pub fn debt_reminder(
        to: &str,
        lang: &str,
        name: &str,
        lines: &[ReminderLine],
        today: NaiveDate,
    ) -> OutgoingEmail {
        let list: String = lines
            .iter()
            .map(|l| {
                format!(
                    "{}: RWF {}, {}\n",
                    l.number,
                    money(l.outstanding),
                    when(lang, l.due_date, today)
                )
            })
            .collect();
        let (subject, text) = match lang {
            "rw" => (
                "Kwibutsa kwishyura — E,Losung Ltd",
                format!(
                    "Muraho {name},\n\nTurabibutsa itariki yo kwishyura izi fagitire:\n\n{list}\nNiba mwamaze kwishyura, mwirengagize ubu butumwa cyangwa muduhamagare.\n\nE,Losung Ltd"
                ),
            ),
            _ => (
                "Payment reminder — E,Losung Ltd",
                format!(
                    "Hello {name},\n\nThis is a reminder of the payment date for:\n\n{list}\nIf you have already paid, please ignore this email or call us.\n\nE,Losung Ltd"
                ),
            ),
        };
        OutgoingEmail {
            to: to.into(),
            subject: subject.into(),
            text,
            ..Default::default()
        }
    }

    /// To staff: customer debts that are near their date or past it.
    pub fn debts_due(
        to: &str,
        lang: &str,
        lines: &[ReminderLine],
        today: NaiveDate,
        link: &str,
    ) -> OutgoingEmail {
        let list: String = lines
            .iter()
            .map(|l| {
                format!(
                    "{} · {} · {} · {}: RWF {}, {}\n",
                    l.number,
                    l.customer,
                    l.phone,
                    l.store,
                    money(l.outstanding),
                    when(lang, l.due_date, today)
                )
            })
            .collect();
        let (subject, text) = match lang {
            "rw" => (
                "Imyenda igeze igihe cyo kwishyurwa — E,Losung Ltd",
                format!(
                    "Muraho,\n\nItariki yo kwishyura iyi myenda iregereje cyangwa yararenze:\n\n{list}\nReba imyenda: {link}\n\nE,Losung Ltd"
                ),
            ),
            _ => (
                "Customer debts due — E,Losung Ltd",
                format!(
                    "Hello,\n\nThese customer debts are near their payment date or past it:\n\n{list}\nSee debts: {link}\n\nE,Losung Ltd"
                ),
            ),
        };
        OutgoingEmail {
            to: to.into(),
            subject: subject.into(),
            text,
            ..Default::default()
        }
    }

    pub fn proforma(to: &str, lang: &str, number: &str, name: &str, pdf: Vec<u8>) -> OutgoingEmail {
        let (subject, text) = match lang {
            "rw" => (
                format!("Proforma {number} — E,Losung Ltd"),
                format!(
                    "Muraho {name},\n\nMurakoze kutugana. Mubona proforma {number} iri kuri ubu butumwa. Niba mufite ikibazo cyangwa mwifuza guhindura ikintu, mudusubize kuri ubu butumwa cyangwa muduhamagare.\n\nE,Losung Ltd"
                ),
            ),
            _ => (
                format!("Proforma {number} — E,Losung Ltd"),
                format!(
                    "Hello {name},\n\nThank you for your interest. Please find proforma {number} attached. If you have any questions or would like changes, reply to this email or call us.\n\nE,Losung Ltd"
                ),
            ),
        };
        OutgoingEmail {
            to: to.into(),
            subject,
            text,
            attachments: vec![EmailAttachment {
                file_name: format!("{number}.pdf"),
                content_type: "application/pdf".into(),
                bytes: pdf,
            }],
        }
    }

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
            ..Default::default()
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
            ..Default::default()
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

    fn email() -> OutgoingEmail {
        OutgoingEmail {
            to: "ann@example.test".into(),
            subject: "Activate".into(),
            text: "Open the link".into(),
            ..Default::default()
        }
    }

    #[test]
    fn mailjet_body_has_one_plain_text_message() {
        let body = mailjet_body("no-reply@example.test", "E,Losung Ltd", &email());
        assert_eq!(
            body,
            json!({"Messages": [{
                "From": {"Email": "no-reply@example.test", "Name": "E,Losung Ltd"},
                "To": [{"Email": "ann@example.test"}],
                "Subject": "Activate",
                "TextPart": "Open the link",
            }]})
        );
    }

    #[test]
    fn mailjet_result_reads_success_and_errors() {
        let ok = json!({"Messages": [{"Status": "success", "To": [{"MessageUUID": "u-1"}]}]});
        assert_eq!(
            mailjet_result(reqwest::StatusCode::CREATED, &ok).unwrap(),
            "u-1"
        );
        let rejected = json!({"Messages": [{"Status": "error", "Errors": [
            {"ErrorCode": "mj-0013", "StatusCode": 400, "ErrorMessage": "sender not validated"}
        ]}]});
        let err = mailjet_result(reqwest::StatusCode::BAD_REQUEST, &rejected).unwrap_err();
        assert!(err.to_string().contains("sender not validated"), "{err}");
        let denied = json!({"ErrorMessage": "API key authentication failed"});
        let err = mailjet_result(reqwest::StatusCode::UNAUTHORIZED, &denied).unwrap_err();
        assert!(err.to_string().contains("401"), "{err}");
        assert!(mailjet_result(reqwest::StatusCode::CREATED, &json!({})).is_err());
    }

    #[tokio::test]
    async fn mailjet_sends_with_basic_auth() {
        use axum::{Json, Router, http::HeaderMap, routing::post};
        let seen: Arc<Mutex<Option<(String, Value)>>> = Arc::default();
        let store = seen.clone();
        // A fallback, not a route, so the route guard in tests/roles_api.rs does not see it.
        let app = Router::new().fallback(
            post(move |headers: HeaderMap, Json(body): Json<Value>| {
                let store = store.clone();
                async move {
                    let auth = headers["authorization"].to_str().unwrap().to_string();
                    *store.lock().unwrap() = Some((auth, body));
                    (
                        axum::http::StatusCode::CREATED,
                        Json(json!({"Messages": [{"Status": "success", "To": [{"MessageUUID": "u-1"}]}]})),
                    )
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let cfg = EmailConfig::Mailjet {
            api_key: "key".into(),
            secret_key: "secret".into(),
        };
        let mut mailer =
            Mailer::from_config(&cfg, "no-reply@example.test", "E,Losung Ltd").unwrap();
        if let Mailer::Mailjet { url, .. } = &mut mailer {
            *url = format!("http://{addr}/v3.1/send");
        }
        mailer.send(email()).await.unwrap();
        let (auth, body) = seen.lock().unwrap().clone().unwrap();
        // base64("key:secret")
        assert_eq!(auth, "Basic a2V5OnNlY3JldA==");
        assert_eq!(body["Messages"][0]["To"][0]["Email"], "ann@example.test");
    }
}
