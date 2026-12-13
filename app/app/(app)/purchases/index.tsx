import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs } from '../../../src/api/client';
import { useList } from '../../../src/api/hooks';
import type { PurchaseSummary } from '../../../src/api/types';
import { date, money } from '../../../src/format';
import { useI18n } from '../../../src/i18n';
import { Badge, ListBody, Pager, Row, statusTone } from '../../../src/ui/data';
import { Button, Field, Screen } from '../../../src/ui/kit';

export default function PurchasesScreen() {
  const { t } = useI18n();
  const router = useRouter();
  const [q, setQ] = useState('');
  const [page, setPage] = useState(1);
  const list = useList<PurchaseSummary>(`/purchases${qs({ q: q.trim(), page, per_page: 25 })}`);
  return (
    <Screen title={t.purchases.title} actions={<Button label={t.purchases.new} onPress={() => router.push('/purchases/new')} />}>
      <Field
        label={t.common.search}
        value={q}
        onChangeText={(v) => {
          setQ(v);
          setPage(1);
        }}
        autoCorrect={false}
      />
      <ListBody
        query={list}
        items={list.data?.items}
        render={(p) => (
          <Row
            key={p.id}
            title={`${p.number ?? '—'} · ${p.supplier_name}`}
            subtitle={[date(p.arrival_date), p.supplier_invoice_no].filter(Boolean).join(' · ')}
            value={money(p.total_cost)}
            badge={<Badge label={t.status[p.status]} tone={statusTone(p.status)} />}
            onPress={() => router.push(`/purchases/${p.id}`)}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
    </Screen>
  );
}
