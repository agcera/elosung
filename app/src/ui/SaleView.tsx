import { useState } from 'react';
import { Text } from 'react-native';

import { saveFile } from '../api/files';
import type { Sale } from '../api/types';
import { daysUntil, dueText } from '../due';
import { date, dateTime, money, qty } from '../format';
import { fill, useI18n } from '../i18n';
import { color } from '../theme';
import { ActionError, Badge, KV, Row, Section, statusTone, Toolbar } from './data';
import { localName, today } from './form';
import { Banner, Button } from './kit';

/** Read-only parts of a sale, shared by the staff sale screen and the customer's invoice screen. */
export function SaleHeader({ sale: s }: { sale: Sale }) {
  const { t } = useI18n();
  return (
    <Section>
      <Toolbar>
        <Badge label={t.status[s.status]} tone={statusTone(s.status)} />
        {s.status === 'POSTED' && s.payment_state ? (
          <Badge label={t.status[s.payment_state as 'PAID'] ?? s.payment_state} tone={statusTone(s.payment_state)} />
        ) : null}
      </Toolbar>
      <KV label={t.sales.customer} value={s.company_name ? `${s.company_name} · ${s.customer_name}` : s.customer_name} />
      <KV label={t.common.store} value={s.store_name} />
      <KV label={t.sales.soldBy} value={s.sold_by_name} />
      <KV label={t.common.date} value={dateTime(s.posted_at ?? s.created_at)} />
      {s.notes ? <KV label={t.common.notes} value={s.notes} /> : null}
      {s.reversal_reason ? <Banner tone="danger">{fill(t.sales.reversedBecause, { reason: s.reversal_reason })}</Banner> : null}
    </Section>
  );
}

export function SaleTotals({ sale: s }: { sale: Sale }) {
  const { t } = useI18n();
  return (
    <Section>
      <KV label={t.sales.subtotal} value={money(s.subtotal)} />
      {Number(s.discount_amount) > 0 ? <KV label={`${t.sales.discount} (${qty(s.discount_percent)}%)`} value={`-${money(s.discount_amount)}`} /> : null}
      <KV label={t.common.total} value={money(s.total)} strong />
      {s.paid !== null ? <KV label={t.sales.paid} value={money(s.paid)} /> : null}
      {s.balance !== null ? <KV label={t.sales.balance} value={money(s.balance)} strong tone={Number(s.balance) > 0 ? 'danger' : undefined} /> : null}
    </Section>
  );
}

/** What is still owed on an invoice and the date or installments it will be paid on. */
export function SaleDebt({ sale: s }: { sale: Sale }) {
  const { t } = useI18n();
  if (s.status !== 'POSTED' || !Number(s.balance ?? 0)) return null;
  return (
    <Section title={t.payments.debtSection}>
      <KV label={t.payments.amountRemaining} value={money(s.balance)} strong tone="danger" />
      <KV label={t.payments.whenPaid} value={s.installments.length > 1 ? t.payments.installments : t.payments.oneTime} />
      {s.installments.map((i) => {
        const left = daysUntil(i.due_date, today());
        const paid = Number(i.outstanding) <= 0;
        return (
          <Row
            key={i.due_date}
            title={date(i.due_date)}
            subtitle={
              paid ? null : <Text style={{ color: left <= 0 ? color.danger : color.muted }}>{dueText(t, left)}</Text>
            }
            value={money(paid ? i.amount : i.outstanding)}
            badge={paid ? <Badge label={t.payments.paidOn} tone="success" /> : null}
          />
        );
      })}
    </Section>
  );
}

export function SaleLines({ sale: s }: { sale: Sale }) {
  const { t, lang } = useI18n();
  return (
    <Section title={t.sales.items}>
      {s.items.map((l) => (
        <Row
          key={l.id}
          title={localName(lang, l)}
          subtitle={[
            `${qty(l.qty)} ${l.unit} × ${money(l.unit_price)}`,
            l.quoted_unit_price && l.quoted_unit_price !== l.unit_price ? fill(t.sales.quoted, { price: money(l.quoted_unit_price) }) : null,
            l.price_outdated ? t.sales.priceOutdated : null,
          ]
            .filter(Boolean)
            .join('\n')}
          value={money(l.line_total)}
          detail={Number(l.discount_amount) > 0 ? `-${money(l.discount_amount)}` : null}
        />
      ))}
    </Section>
  );
}

/** Downloads a PDF from the API and reports failures inline. */
export function usePdf(path: string, filename: string) {
  const [error, setError] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const run = async () => {
    setError(null);
    setBusy(true);
    try {
      await saveFile(path, filename);
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  };
  return { run, busy, error };
}

export function InvoicePdfButton({ sale: s }: { sale: Sale }) {
  const { t, lang } = useI18n();
  const pdf = usePdf(`/sales/${s.id}/pdf?lang=${lang}`, `${s.number ?? 'invoice'}.pdf`);
  return (
    <>
      <ActionError error={pdf.error} />
      <Button variant="secondary" label={`${t.sales.invoice} (${t.common.downloadPdf})`} busy={pdf.busy} onPress={pdf.run} />
    </>
  );
}
