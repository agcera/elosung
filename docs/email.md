# Email

The API sends only transactional email: account activation, customer invitations and password resets. The provider is chosen with `EMAIL_PROVIDER`; the API refuses to start if the provider's settings are missing or invalid.

Shared settings: `EMAIL_FROM` (sender address), `EMAIL_FROM_NAME` (default `E,Losung Ltd`).

## Brevo (`EMAIL_PROVIDER=brevo`)

- Uses the Brevo HTTP API (`POST https://api.brevo.com/v3/smtp/email`) with `BREVO_API_KEY`.
- Verify the sender domain in Brevo before going live.
- Free plan: about 300 emails a day (Brevo documentation, checked 2026-12).

## SMTP (`EMAIL_PROVIDER=smtp`)

| Variable | Meaning |
|---|---|
| `SMTP_HOST` | Server name (required) |
| `SMTP_PORT` | Port (required) |
| `SMTP_TLS` | `starttls` (default), `tls` or `none` |
| `SMTP_USERNAME`, `SMTP_PASSWORD` | Credentials, if the server needs them |

Examples:
- Gmail or Google Workspace: `smtp.gmail.com`, port 587, `starttls`, the full address as username and an App Password (requires 2-step verification). Third-party guides give about 500 messages a day for personal accounts and about 2,000 for Workspace; check Google's own limits page before relying on them.
- Local development: Mailpit from `deploy/docker-compose.yml`, `localhost`, port 1025, `none`; the inbox is at http://localhost:8025.

## Failures

Email is sent in a background task, so a sending failure does not fail the request; the API logs it. An admin can resend an activation from the user's screen.
