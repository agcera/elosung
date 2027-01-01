import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs } from '../../../src/api/client';
import { useList, useSearchTerm } from '../../../src/api/hooks';
import type { Supplier } from '../../../src/api/types';
import { useI18n } from '../../../src/i18n';
import { Badge, Check, FilterBar, KV, Pager, Row, TableList, Toolbar } from '../../../src/ui/data';
import { DetailsSheet } from '../../../src/ui/DetailsSheet';
import { GroupTabs } from '../../../src/ui/GroupTabs';
import { Button, Screen } from '../../../src/ui/kit';
import { useViewing } from '../../../src/ui/useViewing';

export default function SuppliersScreen() {
  const { t } = useI18n();
  const router = useRouter();
  const [q, setQ] = useState('');
  const search = useSearchTerm(q);
  const [inactive, setInactive] = useState(false);
  const [page, setPage] = useState(1);
  const [viewing, setViewing] = useViewing();
  const list = useList<Supplier>(`/suppliers${qs({ q: search, include_inactive: inactive || undefined, page, per_page: 25 })}`);
  const status = (s: Supplier) => (!s.is_active ? <Badge label={t.common.inactive} /> : null);
  return (
    <Screen title={t.suppliers.title} actions={<Button label={t.suppliers.new} onPress={() => router.push('/suppliers/new')} />}>
      <GroupTabs route="suppliers" />
      <FilterBar
        search={q}
        onSearch={(v) => {
          setQ(v);
          setPage(1);
        }}
        active={Number(inactive)}
      >
        <Check
          label={t.common.showInactive}
          value={inactive}
          onChange={(v) => {
            setInactive(v);
            setPage(1);
          }}
        />
      </FilterBar>
      <TableList
        query={list}
        items={list.data?.items}
        keyOf={(s) => s.id}
        onPress={(s) => setViewing(s.id)}
        empty={{ icon: 'suppliers', ...t.empty.suppliers }}
        filtered={!!q}
        columns={[
          { key: 'company', label: t.suppliers.company, flex: 2, cell: (s) => s.company_name },
          { key: 'contact', label: t.suppliers.contact, flex: 1.5, cell: (s) => s.contact_person },
          { key: 'phone', label: t.suppliers.phone, cell: (s) => s.phone },
          { key: 'location', label: t.suppliers.location, cell: (s) => s.location ?? '—' },
          { key: 'status', label: t.common.status, flex: 0.7, cell: (s) => status(s) ?? <Badge label={t.common.active} tone="success" /> },
        ]}
        row={(s) => (
          <Row key={s.id} title={s.company_name} subtitle={[s.contact_person, s.phone].join(' · ')} badge={status(s)} onPress={() => setViewing(s.id)} />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
      <DetailsSheet<Supplier> path={viewing && `/suppliers/${viewing}`} title={(s) => s?.company_name ?? t.suppliers.title} onClose={() => setViewing(null)}>
        {(s) => (
          <>
            <KV label={t.suppliers.contact} value={s.contact_person} />
            <KV label={t.suppliers.phone} value={s.phone} />
            <KV label={t.suppliers.email} value={s.email ?? '—'} />
            <KV label={t.suppliers.tin} value={s.tin ?? '—'} />
            <KV label={t.suppliers.location} value={s.location ?? '—'} />
            <KV label={t.common.status} value={<Badge label={s.is_active ? t.common.active : t.common.inactive} tone={s.is_active ? 'success' : 'neutral'} />} />
            <Toolbar>
              <Button
                label={t.common.edit}
                onPress={() => {
                  setViewing(null);
                  router.push(`/suppliers/${s.id}`);
                }}
              />
            </Toolbar>
          </>
        )}
      </DetailsSheet>
    </Screen>
  );
}
