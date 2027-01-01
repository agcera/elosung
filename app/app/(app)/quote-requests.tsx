import { useRouter } from 'expo-router';
import { useState } from 'react';
import { Linking, View } from 'react-native';

import { qs } from '../../src/api/client';
import { useAction, useApi } from '../../src/api/hooks';
import type { Page, QuoteRequest } from '../../src/api/types';
import { dateTime, qty } from '../../src/format';
import { useI18n } from '../../src/i18n';
import { space } from '../../src/theme';
import { ActionError, Badge, KV, Pager, Row, Segmented, Sheet, TableList, Toolbar } from '../../src/ui/data';
import { GroupTabs } from '../../src/ui/GroupTabs';
import { Button, Screen } from '../../src/ui/kit';
import { RoleGate } from '../../src/ui/SectionStack';

type Status = '' | 'NEW' | 'HANDLED';

export default function QuoteRequestsScreen() {
  const { t } = useI18n();
  const [status, setStatus] = useState<Status>('NEW');
  const [page, setPage] = useState(1);
  const [open, setOpen] = useState<QuoteRequest | null>(null);
  const list = useApi<Page<QuoteRequest>>(`/quote-requests${qs({ status, page, per_page: 25 })}`);
  const q = t.quoteRequests;

  return (
    <RoleGate route="quote-requests">
      <Screen title={q.title}>
        <GroupTabs route="quote-requests" />
        <Segmented<Status>
          value={status}
          options={[
            { value: 'NEW', label: q.NEW },
            { value: 'HANDLED', label: q.HANDLED },
            { value: '', label: t.common.all },
          ]}
          onChange={(v) => {
            setStatus(v);
            setPage(1);
          }}
        />
        <TableList
          query={list}
          items={list.data?.items}
          keyOf={(r) => r.id}
          onPress={setOpen}
          empty={{ icon: 'mail', ...t.empty.quoteRequests }}
          filtered={status === 'HANDLED'}
          columns={[
            { key: 'name', label: t.sales.customer, flex: 2, cell: (r) => (r.company ? `${r.name} · ${r.company}` : r.name) },
            { key: 'phone', label: q.phone, flex: 1.2, cell: (r) => r.phone },
            { key: 'products', label: q.products, right: true, flex: 0.8, cell: (r) => r.items.length },
            { key: 'received', label: q.received, flex: 1.2, cell: (r) => dateTime(r.created_at) },
            { key: 'status', label: t.common.status, cell: (r) => <Badge label={q[r.status]} tone={r.status === 'NEW' ? 'info' : 'neutral'} /> },
          ]}
          row={(r) => (
            <Row
              key={r.id}
              title={r.company ? `${r.name} · ${r.company}` : r.name}
              subtitle={[dateTime(r.created_at), r.phone, r.items.length ? `${q.products}: ${r.items.length}` : null].filter(Boolean).join(' · ')}
              badge={<Badge label={q[r.status]} tone={r.status === 'NEW' ? 'info' : 'neutral'} />}
              onPress={() => setOpen(r)}
            />
          )}
        />
        {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
        {open ? <Details request={open} onClose={() => setOpen(null)} /> : null}
      </Screen>
    </RoleGate>
  );
}

function Details({ request: r, onClose }: { request: QuoteRequest; onClose: () => void }) {
  const { t } = useI18n();
  const q = t.quoteRequests;
  const handled = useAction<void>('POST', `/quote-requests/${r.id}/handled`);
  const router = useRouter();
  return (
    <Sheet visible title={r.name} onClose={onClose}>
      <View style={{ gap: space.sm }}>
        <KV label={q.received} value={dateTime(r.created_at)} />
        <KV label={q.phone} value={r.phone} />
        {r.email ? <KV label={q.email} value={r.email} /> : null}
        {r.company ? <KV label={q.company} value={r.company} /> : null}
        {r.items.map((i) => (
          <KV key={i.product_id} label={i.name} value={qty(i.qty)} />
        ))}
        {r.message ? <KV label={q.message} value={r.message} /> : null}
        {r.proforma_number ? <KV label={q.proforma} value={r.proforma_number} /> : null}
        {r.status === 'HANDLED' ? <KV label={q.handledBy} value={`${r.handled_by_name ?? ''} · ${r.handled_at ? dateTime(r.handled_at) : ''}`} /> : null}
        <ActionError error={handled.error} />
        <Toolbar>
          <Button variant="secondary" label={q.call} onPress={() => Linking.openURL(`tel:${r.phone.replace(/\s/g, '')}`)} />
          {r.email ? <Button variant="secondary" label={q.reply} onPress={() => Linking.openURL(`mailto:${r.email}`)} /> : null}
          {r.proforma_id ? (
            <Button variant="secondary" label={q.openProforma} onPress={() => { onClose(); router.push(`/proformas/${r.proforma_id}`); }} />
          ) : (
            <Button label={q.toProforma} onPress={() => { onClose(); router.push(`/proformas/new?quote=${r.id}`); }} />
          )}
          {r.status === 'NEW' ? (
            <Button variant="secondary" label={q.markHandled} busy={handled.isPending} onPress={() => handled.mutate(undefined, { onSuccess: onClose })} />
          ) : null}
        </Toolbar>
      </View>
    </Sheet>
  );
}
