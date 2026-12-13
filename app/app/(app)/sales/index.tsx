import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs } from '../../../src/api/client';
import { useList, useSearchTerm } from '../../../src/api/hooks';
import type { SaleStatus, SaleSummary } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { dateTime, moneyShort } from '../../../src/format';
import { useI18n } from '../../../src/i18n';
import { Badge, ListBody, Pager, Row, Segmented, statusTone, Toolbar } from '../../../src/ui/data';
import { StoreSelect } from '../../../src/ui/form';
import { Button, Field, Screen } from '../../../src/ui/kit';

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
  return (
    <Screen title={t.sales.title} actions={<Button label={t.sales.new} onPress={() => router.push('/sales/new')} />}>
      <Field label={t.common.search} value={q} onChangeText={change(setQ)} autoCorrect={false} />
      <Segmented
        value={status}
        options={[
          { value: '', label: t.sales.filters.all },
          { value: 'DRAFT', label: t.sales.filters.DRAFT },
          { value: 'POSTED', label: t.sales.filters.POSTED },
          { value: 'REVERSED', label: t.sales.filters.REVERSED },
        ]}
        onChange={change(setStatus)}
      />
      {user.role === 'ADMIN' ? <StoreSelect allowAll value={store} onChange={change(setStore)} /> : null}
      <ListBody
        query={list}
        items={list.data?.items}
        render={(s) => (
          <Row
            key={s.id}
            title={`${s.number ?? t.status.DRAFT} · ${s.company_name || s.customer_name}`}
            subtitle={[dateTime(s.posted_at ?? s.created_at), s.store_name, s.sold_by_name].join(' · ')}
            value={moneyShort(s.total)}
            detail={s.balance && Number(s.balance) > 0 ? `${t.sales.balance} ${moneyShort(s.balance)}` : null}
            badge={
              <Toolbar>
                <Badge label={t.status[s.status]} tone={statusTone(s.status)} />
                {s.status === 'POSTED' && s.payment_state ? (
                  <Badge label={t.status[s.payment_state as 'PAID'] ?? s.payment_state} tone={statusTone(s.payment_state)} />
                ) : null}
              </Toolbar>
            }
            onPress={() => router.push(`/sales/${s.id}`)}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
    </Screen>
  );
}
