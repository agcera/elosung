import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs } from '../../../src/api/client';
import { useList, useSearchTerm } from '../../../src/api/hooks';
import type { DebtRow, PaymentSummary } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { date, dateTime, moneyShort } from '../../../src/format';
import { useI18n } from '../../../src/i18n';
import { Badge, ListBody, Pager, Row, Segmented, statusTone } from '../../../src/ui/data';
import { StoreSelect } from '../../../src/ui/form';
import { Button, Field, Screen } from '../../../src/ui/kit';

export default function PaymentsScreen() {
  const { t } = useI18n();
  const user = useUser();
  const router = useRouter();
  const [view, setView] = useState<'payments' | 'debts'>('payments');
  const [q, setQ] = useState('');
  const search = useSearchTerm(q);
  const [store, setStore] = useState('');
  const [page, setPage] = useState(1);
  const payments = useList<PaymentSummary>(view === 'payments' ? `/payments${qs({ q: search, store_id: store, page, per_page: 25 })}` : null);
  const debts = useList<DebtRow>(view === 'debts' ? `/debts${qs({ q: search, page, per_page: 25 })}` : null);
  const current = view === 'payments' ? payments : debts;
  const change = <T,>(fn: (v: T) => void) => (v: T) => {
    fn(v);
    setPage(1);
  };
  return (
    <Screen title={t.payments.title} actions={<Button label={t.payments.new} onPress={() => router.push('/payments/new')} />}>
      <Segmented
        value={view}
        options={[
          { value: 'payments', label: t.payments.title },
          { value: 'debts', label: t.payments.debts },
        ]}
        onChange={change(setView)}
      />
      <Field label={t.common.search} value={q} onChangeText={change(setQ)} autoCorrect={false} />
      {view === 'payments' && user.role === 'ADMIN' ? <StoreSelect allowAll value={store} onChange={change(setStore)} /> : null}
      {view === 'payments' ? (
        <ListBody
          query={payments}
          items={payments.data?.items}
          render={(p) => (
            <Row
              key={p.id}
              title={`${p.number} · ${p.customer_name}`}
              subtitle={[dateTime(p.paid_at), t.methods[p.method], p.external_ref, p.store_name].filter(Boolean).join(' · ')}
              value={moneyShort(p.amount)}
              badge={p.status !== 'POSTED' ? <Badge label={t.status[p.status]} tone={statusTone(p.status)} /> : null}
              onPress={() => router.push(`/payments/${p.id}`)}
            />
          )}
        />
      ) : (
        <ListBody
          query={debts}
          items={debts.data?.items}
          render={(d) => (
            <Row
              key={d.customer_id}
              title={d.company_name ? `${d.company_name} · ${d.full_name}` : d.full_name}
              subtitle={[d.phone, `${t.customers.openInvoices}: ${d.open_invoices}`, d.oldest_open ? date(d.oldest_open) : null].filter(Boolean).join(' · ')}
              value={moneyShort(d.debt)}
              onPress={() => router.push(`/customers/${d.customer_id}`)}
            />
          )}
        />
      )}
      {current.data ? <Pager page={page} perPage={current.data.per_page} total={current.data.total} onPage={setPage} /> : null}
    </Screen>
  );
}
