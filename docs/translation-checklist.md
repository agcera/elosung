# Kinyarwanda translation checklist

All Kinyarwanda text was written without a native-speaker review. Before release, a native speaker checks each source below, marks it reviewed and returns corrections.

| Source | What it contains | Reviewed |
|---|---|---|
| `app/src/i18n/rw.ts` | App screens: sign-in, activation, password reset, dashboard, settings, role names; admin and manager screens (catalogue, purchasing, stock, transfers, sales, discounts, payments, expenses, customers, reports, users, setup); proformas and the customer's invoices; error messages | No |
| `backend/api/templates/proforma.typ` | Proforma PDF labels and disclaimer | No |
| `backend/api/templates/invoice.typ` | Invoice PDF labels | No |
| `backend/api/src/reports.rs` (`rw` column labels, titles) and `backend/api/src/pdf.rs` (`report`) | Report exports: titles, column headings, filter labels, empty-period message | No |
| `backend/api/src/email.rs` | Activation and password-reset emails | No |

## Rules for reviewers

- Keep placeholders such as `{count}` and `{time}` exactly as written.
- Keep document numbers, currency (RWF) and dates unchanged.
- Prefer the terms customers use in shops over formal or literal translations.
- Each English key in `app/src/i18n/en.ts` must have a Kinyarwanda entry; the TypeScript type check fails if one is missing.
