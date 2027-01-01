import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs } from '../../../src/api/client';
import { useList } from '../../../src/api/hooks';
import type { TransferSummary } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { dateTime, qtyShort } from '../../../src/format';
import { useI18n } from '../../../src/i18n';
import { Badge, CellText, FilterBar, Pager, Row, statusTone, TableList } from '../../../src/ui/data';
import { StoreMultiSelect } from '../../../src/ui/form';
import { GroupTabs } from '../../../src/ui/GroupTabs';
import { Button, Screen } from '../../../src/ui/kit';
import { StoreName } from '../../../src/ui/StoreName';

export default function TransfersScreen() {
  const { t } = useI18n();
  const user = useUser();
  const router = useRouter();
  const admin = user.role === 'ADMIN';
  const [stores, setStores] = useState<string[]>([]);
  const [page, setPage] = useState(1);
  const list = useList<TransferSummary>(`/transfers${qs({ store_ids: stores.join(','), page, per_page: 25 })}`);
  const open = (x: TransferSummary) => router.push(`/transfers/${x.id}`);
  const from = (x: TransferSummary) => <StoreName name={x.from_store_name} main={x.from_main} />;
  const to = (x: TransferSummary) => <StoreName name={x.to_store_name} main={x.to_main} />;
  return (
    <Screen title={t.transfers.title} actions={admin ? <Button label={t.transfers.new} onPress={() => router.push('/transfers/new')} /> : undefined}>
      <GroupTabs route="transfers" />
      {admin ? (
        <FilterBar>
          <StoreMultiSelect
            values={stores}
            onChange={(v) => {
              setStores(v);
              setPage(1);
            }}
          />
        </FilterBar>
      ) : null}
      <TableList
        query={list}
        items={list.data?.items}
        keyOf={(x) => x.id}
        onPress={open}
        empty={{ icon: 'transfers', ...t.empty.transfers }}
        filtered={stores.length > 0}
        columns={[
          { key: 'number', label: t.transfers.number, flex: 1.4, cell: (x) => x.number },
          { key: 'from', label: t.transfers.from, flex: 1.5, cell: (x) => <CellText>{from(x)}</CellText> },
          { key: 'to', label: t.transfers.to, flex: 1.5, cell: (x) => <CellText>{to(x)}</CellText> },
          { key: 'date', label: t.common.date, flex: 1.3, cell: (x) => dateTime(x.posted_at) },
          { key: 'qty', label: t.common.qty, right: true, flex: 0.8, cell: (x) => qtyShort(x.total_qty) },
          { key: 'status', label: t.common.status, cell: (x) => <Badge label={t.status[x.status]} tone={statusTone(x.status)} /> },
        ]}
        row={(x) => (
          <Row
            key={x.id}
            title={
              <>
                {from(x)}
                {' → '}
                {to(x)}
              </>
            }
            subtitle={`${x.number} · ${dateTime(x.posted_at)}`}
            value={qtyShort(x.total_qty)}
            badge={x.status !== 'POSTED' ? <Badge label={t.status[x.status]} tone={statusTone(x.status)} /> : null}
            onPress={() => open(x)}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
    </Screen>
  );
}
