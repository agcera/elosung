import { useRouter } from 'expo-router';
import { useState } from 'react';
import { Text } from 'react-native';

import { qs } from '../../../src/api/client';
import { useList, useSearchTerm } from '../../../src/api/hooks';
import type { DebtRow, DueRow, PaymentSummary } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { dueText } from '../../../src/due';
import { date, dateTime, money, moneyShort } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { color } from '../../../src/theme';
import { Badge, CellText, FilterBar, Pager, Row, Section, Segmented, statusTone, TableList } from '../../../src/ui/data';
import { StoreSelect } from '../../../src/ui/form';
import { Button, Screen } from '../../../src/ui/kit';

export default function PaymentsScreen() {
  const { t } = useI18n();
  const router = useRouter();
  const [view, setView] = useState<'payments' | 'debts'>('payments');
  return (
    <Screen title={t.payments.title} actions={<Button label={t.payments.new} onPress={() => router.push('/payments/new')} />}>
      <DueAlerts />
      <Segmented
        value={view}
        options={[
          { value: 'payments', label: t.payments.title },
          { value: 'debts', label: t.payments.debts, danger: true },
        ]}
        onChange={setView}
      />
      {view === 'payments' ? <Payments /> : <Debts />}
    </Screen>
  );
}

/** Payment dates that passed, are today or are close; nothing when there are none. */
function DueAlerts() {
  const { t } = useI18n();
  const router = useRouter();
  const [page, setPage] = useState(1);
  const due = useList<DueRow>(`/debts/due${qs({ page, per_page: 5 })}`);
  if (!due.data?.items.length) return null;
  return (
    <Section title={`${t.payments.alerts} (${due.data.total})`} style={{ borderColor: color.danger }}>
      {due.data.items.map((d) => (
        <Row
          key={`${d.sale_id}-${d.due_date}`}
          title={`${d.company_name || d.customer_name} · ${d.number}`}
          subtitle={
            <>
              <Text style={{ color: d.days_left > 0 ? color.warning : color.danger }}>{dueText(t, d.days_left)}</Text>
              {` · ${date(d.due_date)} · ${d.phone} · ${d.store_name}`}
            </>
          }
          value={money(d.outstanding)}
          onPress={() => router.push(`/sales/${d.sale_id}`)}
        />
      ))}
      <Pager page={page} perPage={due.data.per_page} total={due.data.total} onPage={setPage} />
    </Section>
  );
}

function Payments() {
  const { t } = useI18n();
  const user = useUser();
  const router = useRouter();
  const [q, setQ] = useState('');
  const search = useSearchTerm(q);
  const [store, setStore] = useState('');
  const [page, setPage] = useState(1);
  const list = useList<PaymentSummary>(`/payments${qs({ q: search, store_id: store, page, per_page: 25 })}`);
  const change = <T,>(fn: (v: T) => void) => (v: T) => {
    fn(v);
    setPage(1);
  };
  const open = (p: PaymentSummary) => router.push(`/payments/${p.id}`);
  const badge = (p: PaymentSummary) => <Badge label={t.status[p.status]} tone={statusTone(p.status)} />;
  return (
    <>
      <FilterBar search={q} onSearch={change(setQ)} active={Number(!!store)}>
        {user.role === 'ADMIN' ? <StoreSelect allowAll branchesOnly value={store} onChange={change(setStore)} /> : null}
      </FilterBar>
      <TableList
        query={list}
        items={list.data?.items}
        keyOf={(p) => p.id}
        onPress={open}
        empty={{ icon: 'payments', ...t.empty.payments }}
        filtered={!!(q || store)}
        columns={[
          { key: 'number', label: t.payments.number, flex: 1.6, cell: (p) => p.number },
          { key: 'customer', label: t.sales.customer, flex: 1.7, cell: (p) => p.customer_name },
          { key: 'date', label: t.payments.paidAt, flex: 1.2, cell: (p) => dateTime(p.paid_at) },
          { key: 'method', label: t.payments.method, cell: (p) => t.methods[p.method] },
          { key: 'ref', label: t.payments.reference, cell: (p) => p.external_ref ?? '—' },
          { key: 'store', label: t.common.store, cell: (p) => p.store_name },
          { key: 'amount', label: t.common.amount, right: true, cell: (p) => money(p.amount) },
          { key: 'status', label: t.common.status, cell: badge },
        ]}
        row={(p) => (
          <Row
            key={p.id}
            title={p.customer_name}
            subtitle={[p.number, dateTime(p.paid_at), t.methods[p.method], p.external_ref, p.store_name].filter(Boolean).join(' · ')}
            value={moneyShort(p.amount)}
            badge={p.status !== 'POSTED' ? badge(p) : null}
            onPress={() => open(p)}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
    </>
  );
}

function Debts() {
  const { t } = useI18n();
  const router = useRouter();
  const [q, setQ] = useState('');
  const search = useSearchTerm(q);
  const [page, setPage] = useState(1);
  const list = useList<DebtRow>(`/debts${qs({ q: search, page, per_page: 25 })}`);
  const name = (d: DebtRow) => (d.company_name ? `${d.company_name} · ${d.full_name}` : d.full_name);
  const open = (d: DebtRow) => router.push(`/customers?view=${d.customer_id}`);
  const late = (d: DebtRow) => Number(d.overdue) > 0;
  return (
    <>
      <FilterBar
        search={q}
        onSearch={(v) => {
          setQ(v);
          setPage(1);
        }}
      />
      <TableList
        query={list}
        items={list.data?.items}
        keyOf={(d) => d.customer_id}
        onPress={open}
        empty={{ icon: 'check', ...t.empty.debts }}
        filtered={!!q}
        columns={[
          { key: 'customer', label: t.sales.customer, flex: 2.2, cell: name },
          { key: 'phone', label: t.customers.phone, flex: 1.2, cell: (d) => d.phone },
          { key: 'open', label: t.payments.openInvoices, right: true, cell: (d) => d.open_invoices },
          { key: 'next', label: t.payments.nextDue, flex: 1.2, cell: (d) => (d.next_due ? date(d.next_due) : '—') },
          {
            key: 'overdue',
            label: t.payments.overdue,
            right: true,
            cell: (d) => (
              <CellText right tone={late(d) ? 'danger' : undefined}>
                {late(d) ? money(d.overdue) : '0'}
              </CellText>
            ),
          },
          {
            key: 'debt',
            label: t.customers.debt,
            right: true,
            cell: (d) => (
              <CellText right tone="danger">
                {money(d.debt)}
              </CellText>
            ),
          },
        ]}
        row={(d) => (
          <Row
            key={d.customer_id}
            title={name(d)}
            subtitle={[d.phone, `${t.payments.openInvoices}: ${d.open_invoices}`, d.next_due ? fill(t.customers.dueOn, { date: date(d.next_due) }) : null]
              .filter(Boolean)
              .join(' · ')}
            value={moneyShort(d.debt)}
            detail={late(d) ? <Text style={{ color: color.danger }}>{`${t.payments.overdue} ${moneyShort(d.overdue)}`}</Text> : null}
            onPress={() => open(d)}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
    </>
  );
}
