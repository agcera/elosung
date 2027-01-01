import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs } from '../../../src/api/client';
import { useList, useSearchTerm } from '../../../src/api/hooks';
import type { PurchaseSummary } from '../../../src/api/types';
import { date, money, moneyShort } from '../../../src/format';
import { useI18n } from '../../../src/i18n';
import { Badge, FilterBar, Pager, Row, statusTone, TableList } from '../../../src/ui/data';
import { GroupTabs } from '../../../src/ui/GroupTabs';
import { Button, Screen } from '../../../src/ui/kit';

export default function PurchasesScreen() {
  const { t } = useI18n();
  const router = useRouter();
  const [q, setQ] = useState('');
  const search = useSearchTerm(q);
  const [page, setPage] = useState(1);
  const list = useList<PurchaseSummary>(`/purchases${qs({ q: search, page, per_page: 25 })}`);
  const open = (p: PurchaseSummary) => router.push(`/purchases/${p.id}`);
  const badge = (p: PurchaseSummary) => <Badge label={t.status[p.status]} tone={statusTone(p.status)} />;
  return (
    <Screen title={t.purchases.title} actions={<Button label={t.purchases.new} onPress={() => router.push('/purchases/new')} />}>
      <GroupTabs route="purchases" />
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
        keyOf={(p) => p.id}
        onPress={open}
        empty={{ icon: 'purchases', ...t.empty.purchases }}
        filtered={!!q}
        columns={[
          { key: 'number', label: t.purchases.number, flex: 1.4, cell: (p) => p.number ?? '—' },
          { key: 'supplier', label: t.purchases.supplier, flex: 2, cell: (p) => p.supplier_name },
          { key: 'date', label: t.purchases.purchaseDate, cell: (p) => date(p.purchase_date) },
          { key: 'total', label: t.purchases.totalCost, right: true, cell: (p) => money(p.total_cost) },
          { key: 'status', label: t.common.status, cell: badge },
        ]}
        row={(p) => (
          <Row
            key={p.id}
            title={p.supplier_name}
            subtitle={`${p.number ?? '—'} · ${date(p.purchase_date)}`}
            value={moneyShort(p.total_cost)}
            badge={badge(p)}
            onPress={() => open(p)}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
    </Screen>
  );
}
