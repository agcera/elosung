import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs } from '../../../src/api/client';
import { useList, useSearchTerm } from '../../../src/api/hooks';
import type { SaleStatus, SaleSummary } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { dateTime, money, moneyShort } from '../../../src/format';
import { useI18n } from '../../../src/i18n';
import { Badge, CellText, FilterBar, Pager, Row, statusTone, TableList, Toolbar } from '../../../src/ui/data';
import { SelectField, StoreSelect } from '../../../src/ui/form';
import { GroupTabs } from '../../../src/ui/GroupTabs';
import { Button, Screen } from '../../../src/ui/kit';

export default function SalesScreen() {
  const { t } = useI18n();
  const user = useUser();
  const router = useRouter();
  const [status, setStatus] = useState<SaleStatus | ''>('');
  const [store, setStore] = useState('');
  const [q, setQ] = useState('');
  const search = useSearchTerm(q);
  const [page, setPage] = useState(1);
  const list = useList<SaleSummary>(`/sales${qs({ status, store_id: store, q: search, page, per_page: 25 })}`);
  const change = <T,>(fn: (v: T) => void) => (v: T) => {
    fn(v);
    setPage(1);
  };
  const open = (s: SaleSummary) => router.push(`/sales/${s.id}`);
  const owed = (s: SaleSummary) => Number(s.balance ?? 0) > 0;
  const badges = (s: SaleSummary) => (
    <Toolbar>
      {s.status === 'POSTED' && s.payment_state ? (
        <Badge label={t.status[s.payment_state as 'PAID'] ?? s.payment_state} tone={statusTone(s.payment_state)} />
      ) : (
        <Badge label={t.status[s.status]} tone={statusTone(s.status)} />
      )}
    </Toolbar>
  );
  return (
    <Screen title={t.sales.title} actions={<Button label={t.sales.new} onPress={() => router.push('/sales/new')} />}>
      <GroupTabs route="sales" />
      <FilterBar search={q} onSearch={change(setQ)} active={Number(!!status) + Number(!!store)}>
        <SelectField<SaleStatus | ''>
          label={t.common.status}
          value={status}
          options={[
            { value: '', label: t.sales.filters.all },
            { value: 'DRAFT', label: t.sales.filters.DRAFT },
            { value: 'POSTED', label: t.sales.filters.POSTED },
            { value: 'REVERSED', label: t.sales.filters.REVERSED },
          ]}
          onChange={change(setStatus)}
        />
        {user.role === 'ADMIN' ? <StoreSelect allowAll branchesOnly value={store} onChange={change(setStore)} /> : null}
      </FilterBar>
      <TableList
        query={list}
        items={list.data?.items}
        keyOf={(s) => s.id}
        onPress={open}
        empty={{ icon: 'sales', ...t.empty.sales }}
        filtered={!!(q || status || store)}
        columns={[
          { key: 'number', label: t.sales.number, flex: 1.6, cell: (s) => s.number ?? '—' },
          { key: 'customer', label: t.sales.customer, flex: 1.6, cell: (s) => s.company_name || s.customer_name },
          { key: 'date', label: t.common.date, flex: 1.2, cell: (s) => dateTime(s.posted_at ?? s.created_at) },
          { key: 'store', label: t.common.store, cell: (s) => s.store_name },
          { key: 'seller', label: t.sales.seller, flex: 1.1, cell: (s) => s.sold_by_name },
          { key: 'total', label: t.common.total, right: true, cell: (s) => money(s.total) },
          {
            key: 'balance',
            label: t.sales.balance,
            right: true,
            cell: (s) => (
              <CellText right tone={owed(s) ? 'danger' : undefined}>
                {s.balance === null ? '—' : money(s.balance)}
              </CellText>
            ),
          },
          { key: 'status', label: t.common.status, cell: badges },
        ]}
        row={(s) => (
          <Row
            key={s.id}
            title={s.company_name || s.customer_name}
            subtitle={[s.number ?? t.status.DRAFT, dateTime(s.posted_at ?? s.created_at), s.store_name, s.sold_by_name].join(' · ')}
            value={moneyShort(s.total)}
            detail={owed(s) ? `${t.sales.balance} ${moneyShort(s.balance)}` : null}
            badge={badges(s)}
            onPress={() => open(s)}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
    </Screen>
  );
}
