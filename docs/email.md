# Email

The API sends only transactional email: account activation, customer invitations and password resets. The provider is chosen with `EMAIL_PROVIDER` (`mailjet` or `smtp`); the API refuses to start if the provider's settings are missing or invalid.

Shared settings: `EMAIL_FROM` (sender address), `EMAIL_FROM_NAME` (default `E,Losung Ltd`).

## Mailjet (`EMAIL_PROVIDER=mailjet`, production)

- Sends through the Send API v3.1 (`POST https://api.mailjet.com/v3.1/send`) with HTTP Basic authentication: `MAILJET_API_KEY` as username, `MAILJET_SECRET_KEY` as password.
- `EMAIL_FROM` must be a sender Mailjet has validated. Validate the whole domain with the DNS records Mailjet gives; a single validated address on a free mailbox (such as Gmail) is likely to land in spam.
- Free plan: 6,000 emails a month, at most 200 a day (Mailjet's pricing page as quoted in search results, 2026-12; confirm on the plan page at signup). That covers activations, invitations and password resets for this business.

## SMTP (`EMAIL_PROVIDER=smtp`, local development)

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
