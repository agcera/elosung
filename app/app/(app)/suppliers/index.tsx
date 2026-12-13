import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs } from '../../../src/api/client';
import { useList, useSearchTerm } from '../../../src/api/hooks';
import type { Supplier } from '../../../src/api/types';
import { useI18n } from '../../../src/i18n';
import { Badge, Check, ListBody, Pager, Row } from '../../../src/ui/data';
import { Button, Field, Screen } from '../../../src/ui/kit';

export default function SuppliersScreen() {
  const { t } = useI18n();
  const router = useRouter();
  const [q, setQ] = useState('');
  const search = useSearchTerm(q);
  const [inactive, setInactive] = useState(false);
  const [page, setPage] = useState(1);
  const list = useList<Supplier>(`/suppliers${qs({ q: search, include_inactive: inactive || undefined, page, per_page: 25 })}`);
  return (
    <Screen title={t.suppliers.title} actions={<Button label={t.suppliers.new} onPress={() => router.push('/suppliers/new')} />}>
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
        render={(s) => (
          <Row
            key={s.id}
            title={s.company_name}
            subtitle={[s.contact_person, s.phone].join(' · ')}
            badge={!s.is_active ? <Badge label={t.common.inactive} /> : null}
            onPress={() => router.push(`/suppliers/${s.id}`)}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
    </Screen>
  );
}
