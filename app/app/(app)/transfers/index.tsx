import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs } from '../../../src/api/client';
import { useList } from '../../../src/api/hooks';
import type { TransferSummary } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { dateTime, qtyShort } from '../../../src/format';
import { useI18n } from '../../../src/i18n';
import { Badge, ListBody, Pager, Row, statusTone } from '../../../src/ui/data';
import { StoreSelect } from '../../../src/ui/form';
import { Button, Screen } from '../../../src/ui/kit';

export default function TransfersScreen() {
  const { t } = useI18n();
  const user = useUser();
  const router = useRouter();
  const admin = user.role === 'ADMIN';
  const [store, setStore] = useState('');
  const [page, setPage] = useState(1);
  const list = useList<TransferSummary>(`/transfers${qs({ store_id: store, page, per_page: 25 })}`);
  return (
    <Screen title={t.transfers.title} actions={admin ? <Button label={t.transfers.new} onPress={() => router.push('/transfers/new')} /> : undefined}>
      {admin ? (
        <StoreSelect
          allowAll
          value={store}
          onChange={(v) => {
            setStore(v);
            setPage(1);
          }}
        />
      ) : null}
      <ListBody
        query={list}
        items={list.data?.items}
        render={(x) => (
          <Row
            key={x.id}
            title={`${x.number} · ${x.from_store_name} → ${x.to_store_name}`}
            subtitle={dateTime(x.posted_at)}
            value={qtyShort(x.total_qty)}
            badge={x.status !== 'POSTED' ? <Badge label={t.status[x.status]} tone={statusTone(x.status)} /> : null}
            onPress={() => router.push(`/transfers/${x.id}`)}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
    </Screen>
  );
}
