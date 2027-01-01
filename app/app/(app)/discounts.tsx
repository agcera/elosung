import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs } from '../../src/api/client';
import { useAction, useList } from '../../src/api/hooks';
import type { Discount } from '../../src/api/types';
import { dateTime, qty } from '../../src/format';
import { fill, useI18n } from '../../src/i18n';
import { ActionError, Badge, ListBody, Pager, Row, Segmented, statusTone, Toolbar } from '../../src/ui/data';
import { GroupTabs } from '../../src/ui/GroupTabs';
import { Button, Screen } from '../../src/ui/kit';
import { RoleGate } from '../../src/ui/SectionStack';

type Filter = 'PENDING' | 'APPROVED' | 'REJECTED' | '';

export default function DiscountsScreen() {
  const { t } = useI18n();
  const [status, setStatus] = useState<Filter>('PENDING');
  const [page, setPage] = useState(1);
  const list = useList<Discount>(`/discount-requests${qs({ status, page, per_page: 25 })}`);
  return (
    <RoleGate route="discounts">
      <Screen title={t.discounts.title}>
        <GroupTabs route="discounts" />
        <Segmented
          value={status}
          options={[
            { value: 'PENDING', label: t.status.PENDING },
            { value: 'APPROVED', label: t.status.APPROVED },
            { value: 'REJECTED', label: t.status.REJECTED },
            { value: '', label: t.common.all },
          ]}
          onChange={(v) => {
            setStatus(v);
            setPage(1);
          }}
        />
        <ListBody
          query={list}
          items={list.data?.items}
          empty={{ icon: 'discounts', ...t.empty.discounts }}
          filtered={status === 'APPROVED' || status === 'REJECTED'}
          render={(d) => <DiscountRow key={d.id} discount={d} />}
        />
        {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
      </Screen>
    </RoleGate>
  );
}

function DiscountRow({ discount: d }: { discount: Discount }) {
  const { t } = useI18n();
  const router = useRouter();
  const approve = useAction<object>('POST', `/discount-requests/${d.id}/approve`);
  const reject = useAction<object>('POST', `/discount-requests/${d.id}/reject`);
  return (
    <>
      <Row
        title={`${qty(d.percent)}% · ${d.reason}`}
        subtitle={`${fill(t.discounts.requestedBy, { name: d.requested_by_name })} · ${dateTime(d.requested_at)}`}
        badge={
          d.status === 'PENDING' ? (
            <Toolbar>
              <Button label={t.discounts.approve} busy={approve.isPending} onPress={() => approve.mutate({})} />
              <Button variant="secondary" label={t.discounts.reject} busy={reject.isPending} onPress={() => reject.mutate({})} />
              <Button variant="ghost" label={t.discounts.sale} onPress={() => router.push(`/sales/${d.sale_id}`)} />
            </Toolbar>
          ) : (
            <Badge label={t.status[d.status]} tone={statusTone(d.status)} />
          )
        }
        onPress={d.status === 'PENDING' ? undefined : () => router.push(`/sales/${d.sale_id}`)}
      />
      <ActionError error={approve.error ?? reject.error} />
    </>
  );
}
