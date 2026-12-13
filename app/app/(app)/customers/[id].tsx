import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator } from 'react-native';

import { useAction, useApi } from '../../../src/api/hooks';
import type { Customer, Statement } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { date, moneyShort } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { color } from '../../../src/theme';
import { blankCustomer, customerBody, CustomerFieldsView, customerValid, fromCustomer, type CustomerFields } from '../../../src/ui/CustomerForm';
import { ActionError, Badge, ErrorRetry, KV, Row, Section, statusTone, Toolbar } from '../../../src/ui/data';
import { Banner, Button, Screen } from '../../../src/ui/kit';

export default function CustomerScreen() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const isNew = id === 'new';
  const { t } = useI18n();
  const user = useUser();
  const customer = useApi<Customer>(isNew ? null : `/customers/${id}`);
  const c = customer.data;
  const readOnly = user.role === 'MARKETER';

  if (!isNew && !c) {
    return (
      <Screen title={t.customers.title} back="/customers">
        {customer.isError ? <ErrorRetry error={customer.error} onRetry={() => customer.refetch()} /> : <ActivityIndicator color={color.brand} />}
      </Screen>
    );
  }
  return (
    <Screen title={c?.company_name || c?.full_name || t.customers.new} back="/customers">
      {readOnly ? (
        c ? (
          <Section>
            <KV label={t.customers.fullName} value={c.full_name} />
            {c.company_name ? <KV label={t.customers.company} value={c.company_name} /> : null}
            <KV label={t.customers.phone} value={c.phone} />
            {c.email ? <KV label={t.customers.email} value={c.email} /> : null}
            {c.tin ? <KV label={t.customers.tin} value={c.tin} /> : null}
            {c.location ? <KV label={t.customers.location} value={c.location} /> : null}
          </Section>
        ) : null
      ) : (
        <>
          {c ? <CustomerStatement customer={c} /> : null}
          <CustomerEditor key={c?.id ?? 'new'} customer={c} />
        </>
      )}
    </Screen>
  );
}

function CustomerEditor({ customer: c }: { customer?: Customer }) {
  const { t } = useI18n();
  const router = useRouter();
  const isNew = !c;
  const [f, setF] = useState<CustomerFields>(() => (c ? fromCustomer(c) : blankCustomer));
  const [tried, setTried] = useState(false);
  const [saved, setSaved] = useState(false);
  const create = useAction<object, Customer>('POST', '/customers');
  const update = useAction<object, Customer>('PATCH', `/customers/${c?.id}`);
  const action = isNew ? create : update;

  const submit = () => {
    setTried(true);
    if (!customerValid(f)) return;
    action.mutate(customerBody(f, !isNew), {
      onSuccess: (x) => (isNew ? router.replace(`/customers/${x.id}`) : setSaved(true)),
    });
  };

  return (
      <Section>
        <CustomerFieldsView
          value={f}
          onChange={(v) => {
            setSaved(false);
            setF(v);
          }}
          tried={tried}
          showActive={!isNew}
        />
        <ActionError error={action.error} />
        {saved ? <Banner tone="success">{t.common.saved}</Banner> : null}
        <Button label={isNew ? t.common.create : t.common.save} busy={action.isPending} onPress={submit} />
      </Section>
  );
}

function CustomerStatement({ customer: c }: { customer: Customer }) {
  const { t } = useI18n();
  const router = useRouter();
  const statement = useApi<Statement>(`/customers/${c.id}/statement`);
  const invite = useAction<object>('POST', `/customers/${c.id}/invite`);
  const s = statement.data;
  return (
    <>
      <Section title={t.customers.statement}>
        {s ? (
          <>
            <KV label={t.customers.debt} value={moneyShort(s.debt)} strong />
            {s.invoices.length ? (
              s.invoices.map((i) => (
                <Row
                  key={i.sale_id}
                  title={i.number}
                  subtitle={`${date(i.posted_at)} · ${fill(t.customers.days, { days: i.age_days })}`}
                  value={moneyShort(i.balance)}
                  detail={`${t.common.total} ${moneyShort(i.total)}`}
                  badge={<Badge label={t.status[i.payment_state as 'UNPAID'] ?? i.payment_state} tone={statusTone(i.payment_state)} />}
                  onPress={() => router.push(`/sales/${i.sale_id}`)}
                />
              ))
            ) : (
              <Banner tone="success">{t.customers.noDebt}</Banner>
            )}
          </>
        ) : statement.isError ? (
          <ErrorRetry error={statement.error} onRetry={() => statement.refetch()} />
        ) : (
          <ActivityIndicator color={color.brand} />
        )}
        <Toolbar>
          {s && Number(s.debt) > 0 ? (
            <Button label={t.customers.record} onPress={() => router.push(`/payments/new?customer=${c.id}`)} />
          ) : null}
          <Button variant="secondary" label={t.sales.new} onPress={() => router.push(`/sales/new?customer=${c.id}`)} />
        </Toolbar>
      </Section>
      <Section>
        <KV label={t.customers.appAccess} value={t.customers.login[c.login_status as 'NONE'] ?? c.login_status} />
        {invite.isSuccess ? <Banner tone="success">{t.customers.invited}</Banner> : null}
        {c.login_status === 'NONE' && c.email ? (
          <>
            <ActionError error={invite.error} />
            <Button variant="secondary" label={t.customers.invite} busy={invite.isPending} onPress={() => invite.mutate({})} />
          </>
        ) : null}
      </Section>
    </>
  );
}
