import { useRouter } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator, Pressable, ScrollView, Text } from 'react-native';

import { qs } from '../../../src/api/client';
import { useAction, useApi, useList, useSearchTerm } from '../../../src/api/hooks';
import type { Customer, Statement } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { date, money, moneyShort } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { color, font, radius, type } from '../../../src/theme';
import { ActionError, Badge, CellText, Check, ErrorRetry, FilterBar, KV, Pager, Row, statusTone, TableList, Toolbar } from '../../../src/ui/data';
import { DetailsSheet } from '../../../src/ui/DetailsSheet';
import { today } from '../../../src/ui/form';
import { Banner, Button, Screen } from '../../../src/ui/kit';
import { useViewing } from '../../../src/ui/useViewing';

const LETTERS = [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'];
const nameOf = (c: Customer) => (c.company_name ? `${c.company_name} · ${c.full_name}` : c.full_name);

export default function CustomersScreen() {
  const { t } = useI18n();
  const router = useRouter();
  const staff = useUser().role !== 'MARKETER';
  const [q, setQ] = useState('');
  const search = useSearchTerm(q);
  const [letter, setLetter] = useState('');
  const [withDebt, setWithDebt] = useState(false);
  const [inactive, setInactive] = useState(false);
  const [page, setPage] = useState(1);
  const [viewing, setViewing] = useViewing();
  const list = useList<Customer>(
    `/customers${qs({ q: search, letter, with_debt: withDebt || undefined, include_inactive: inactive || undefined, page, per_page: 25 })}`,
  );
  const change = <T,>(fn: (v: T) => void) => (v: T) => {
    fn(v);
    setPage(1);
  };
  const owes = (c: Customer) => Number(c.debt ?? 0) > 0;
  const badge = (c: Customer) =>
    !c.is_active ? <Badge label={t.common.inactive} /> : c.login_status !== 'NONE' ? <Badge label={t.customers.login[c.login_status as 'ACTIVE']} tone="info" /> : null;
  return (
    <Screen title={t.customers.title} actions={staff ? <Button label={t.customers.new} onPress={() => router.push('/customers/new')} /> : undefined}>
      <FilterBar
        search={q}
        onSearch={change(setQ)}
        active={Number(withDebt) + Number(inactive)}
        footer={<LetterStrip value={letter} onChange={change(setLetter)} />}
      >
        {staff ? <Check label={t.customers.withDebt} value={withDebt} onChange={change(setWithDebt)} /> : null}
        <Check label={t.common.showInactive} value={inactive} onChange={change(setInactive)} />
      </FilterBar>
      <TableList
        query={list}
        items={list.data?.items}
        keyOf={(c) => c.id}
        onPress={(c) => setViewing(c.id)}
        empty={{ icon: 'customers', ...t.empty.customers }}
        filtered={!!(q || letter) || withDebt}
        columns={[
          { key: 'name', label: t.sales.customer, flex: 2.4, cell: nameOf },
          { key: 'phone', label: t.customers.phone, flex: 1.2, cell: (c) => c.phone },
          { key: 'location', label: t.customers.location, flex: 1.2, cell: (c) => c.location ?? '—' },
          ...(staff
            ? [
                {
                  key: 'debt',
                  label: t.customers.debt,
                  right: true,
                  cell: (c: Customer) => (
                    <CellText right tone={owes(c) ? 'danger' : undefined}>
                      {owes(c) ? money(c.debt) : '0'}
                    </CellText>
                  ),
                },
              ]
            : []),
          { key: 'app', label: t.common.status, flex: 1.1, cell: (c) => badge(c) ?? <Badge label={t.common.active} tone="success" /> },
        ]}
        row={(c) => (
          <Row
            key={c.id}
            title={nameOf(c)}
            subtitle={[c.phone, c.location].filter(Boolean).join(' · ')}
            detail={owes(c) ? <Text style={{ color: color.danger }}>{fill(t.payments.owes, { amount: moneyShort(c.debt) })}</Text> : null}
            badge={badge(c)}
            onPress={() => setViewing(c.id)}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
      <DetailsSheet<Customer> path={viewing && `/customers/${viewing}`} title={(c) => c?.company_name || c?.full_name || t.customers.title} onClose={() => setViewing(null)}>
        {(c) => <CustomerDetails customer={c} staff={staff} onClose={() => setViewing(null)} />}
      </DetailsSheet>
    </Screen>
  );
}

/** First letter of the customer's name; tapping the chosen one again clears it. */
function LetterStrip({ value, onChange }: { value: string; onChange: (l: string) => void }) {
  const { t } = useI18n();
  return (
    <ScrollView horizontal showsHorizontalScrollIndicator={false} accessibilityLabel={t.customers.letter} contentContainerStyle={{ gap: 2 }}>
      {['', ...LETTERS].map((l) => {
        const on = l === value;
        return (
          <Pressable
            key={l || 'all'}
            accessibilityRole="button"
            accessibilityState={{ selected: on }}
            onPress={() => onChange(on ? '' : l)}
            style={{ minWidth: 32, height: 36, paddingHorizontal: 8, alignItems: 'center', justifyContent: 'center', borderRadius: radius.sm, backgroundColor: on ? color.brand : 'transparent' }}
          >
            <Text style={[type.small, { fontFamily: font.semibold, color: on ? '#FFFFFF' : color.text }]}>{l || t.common.all}</Text>
          </Pressable>
        );
      })}
    </ScrollView>
  );
}

function CustomerDetails({ customer: c, staff, onClose }: { customer: Customer; staff: boolean; onClose: () => void }) {
  const { t } = useI18n();
  const router = useRouter();
  const statement = useApi<Statement>(staff ? `/customers/${c.id}/statement` : null);
  const invite = useAction<object>('POST', `/customers/${c.id}/invite`);
  const s = statement.data;
  const go = (href: `/${string}`) => {
    onClose();
    router.push(href);
  };
  const due = (next: string | null) =>
    next ? ` · ${fill(next < today() ? t.customers.overdueSince : t.customers.dueOn, { date: date(next) })}` : '';
  return (
    <>
      <KV label={t.customers.fullName} value={c.full_name} />
      {c.company_name ? <KV label={t.customers.company} value={c.company_name} /> : null}
      <KV label={t.customers.phone} value={c.phone} />
      <KV label={t.customers.email} value={c.email ?? '—'} />
      <KV label={t.customers.tin} value={c.tin ?? '—'} />
      <KV label={t.customers.location} value={c.location ?? '—'} />
      <KV label={t.customers.appAccess} value={t.customers.login[c.login_status as 'NONE'] ?? c.login_status} />
      {staff ? (
        <>
          {s ? (
            <>
              <KV label={t.customers.debt} value={money(s.debt)} strong tone={Number(s.debt) > 0 ? 'danger' : undefined} />
              {s.invoices.map((i) => (
                <Row
                  key={i.sale_id}
                  title={i.number}
                  subtitle={`${date(i.posted_at)}${Number(i.balance) > 0 ? due(i.next_due) : ''}`}
                  value={moneyShort(i.balance)}
                  detail={`${t.common.total} ${moneyShort(i.total)}`}
                  badge={<Badge label={t.status[i.payment_state as 'UNPAID'] ?? i.payment_state} tone={statusTone(i.payment_state)} />}
                  onPress={() => go(`/sales/${i.sale_id}`)}
                />
              ))}
            </>
          ) : statement.isError ? (
            <ErrorRetry error={statement.error} onRetry={() => statement.refetch()} />
          ) : (
            <ActivityIndicator color={color.brand} />
          )}
          {invite.isSuccess ? <Banner tone="success">{t.customers.invited}</Banner> : null}
          <ActionError error={invite.error} />
          <Toolbar>
            <Button label={t.common.edit} onPress={() => go(`/customers/${c.id}`)} />
            {s && Number(s.debt) > 0 ? <Button variant="secondary" label={t.customers.record} onPress={() => go(`/payments/new?customer=${c.id}`)} /> : null}
            <Button variant="secondary" label={t.sales.new} onPress={() => go(`/sales/new?customer=${c.id}`)} />
            {c.login_status === 'NONE' && c.email ? (
              <Button variant="secondary" label={t.customers.invite} busy={invite.isPending} onPress={() => invite.mutate({})} />
            ) : null}
          </Toolbar>
        </>
      ) : null}
    </>
  );
}
