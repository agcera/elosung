import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs } from '../../../src/api/client';
import { useList, useSearchTerm } from '../../../src/api/hooks';
import type { Customer } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { useI18n } from '../../../src/i18n';
import { Badge, Check, ListBody, Pager, Row } from '../../../src/ui/data';
import { Button, Field, Screen } from '../../../src/ui/kit';

export default function CustomersScreen() {
  const { t } = useI18n();
  const router = useRouter();
  const user = useUser();
  const [q, setQ] = useState('');
  const search = useSearchTerm(q);
  const [inactive, setInactive] = useState(false);
  const [page, setPage] = useState(1);
  const list = useList<Customer>(`/customers${qs({ q: search, include_inactive: inactive || undefined, page, per_page: 25 })}`);
  return (
    <Screen
      title={t.customers.title}
      actions={user.role === 'MARKETER' ? undefined : <Button label={t.customers.new} onPress={() => router.push('/customers/new')} />}
    >
      <Field
        label={t.common.search}
        value={q}
        onChangeText={(v) => {
          setQ(v);
          setPage(1);
        }}
        autoCorrect={false}
      />
      <Check label={t.common.showInactive} value={inactive} onChange={setInactive} />
      <ListBody
        query={list}
        items={list.data?.items}
        render={(c) => (
          <Row
            key={c.id}
            title={c.company_name ? `${c.company_name} · ${c.full_name}` : c.full_name}
            subtitle={[c.phone, c.location].filter(Boolean).join(' · ')}
            badge={!c.is_active ? <Badge label={t.common.inactive} /> : c.login_status !== 'NONE' ? <Badge label={t.customers.login[c.login_status as 'ACTIVE']} tone="info" /> : null}
            onPress={() => router.push(`/customers/${c.id}`)}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
    </Screen>
  );
}
