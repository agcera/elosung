import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs } from '../../../src/api/client';
import { useList, useSearchTerm } from '../../../src/api/hooks';
import type { ProformaStatus, ProformaSummary } from '../../../src/api/types';
import { date, money, moneyShort } from '../../../src/format';
import { useI18n } from '../../../src/i18n';
import { Badge, FilterBar, Pager, Row, statusTone, TableList } from '../../../src/ui/data';
import { SelectField } from '../../../src/ui/form';
import { GroupTabs } from '../../../src/ui/GroupTabs';
import { Button, Screen } from '../../../src/ui/kit';

const STATUSES: ProformaStatus[] = ['PENDING', 'PARTIALLY_CONVERTED', 'CONVERTED', 'EXPIRED', 'CANCELLED'];

export default function ProformasScreen() {
  const { t } = useI18n();
  const router = useRouter();
  const [q, setQ] = useState('');
  const search = useSearchTerm(q);
  const [status, setStatus] = useState<ProformaStatus | ''>('');
  const [page, setPage] = useState(1);
  const list = useList<ProformaSummary>(`/proformas${qs({ q: search, status, page, per_page: 25 })}`);
  const open = (p: ProformaSummary) => router.push(`/proformas/${p.id}`);
  const badge = (p: ProformaSummary) => <Badge label={t.status[p.status]} tone={statusTone(p.status)} />;

  return (
    <Screen
      title={t.proformas.title}
      actions={<Button label={t.proformas.new} onPress={() => router.push('/proformas/new')} />}
    >
      <GroupTabs route="proformas" />
      <FilterBar
        search={q}
        onSearch={(v) => {
          setQ(v);
          setPage(1);
        }}
        active={Number(!!status)}
      >
        <SelectField<ProformaStatus | ''>
          label={t.common.status}
          value={status}
          options={[{ value: '', label: t.common.all }, ...STATUSES.map((s) => ({ value: s, label: t.status[s] }))]}
          onChange={(v) => {
            setStatus(v);
            setPage(1);
          }}
        />
      </FilterBar>
      <TableList
        query={list}
        items={list.data?.items}
        keyOf={(p) => p.id}
        onPress={open}
        empty={{ icon: 'proformas', ...t.empty.proformas }}
        filtered={!!(q || status)}
        columns={[
          { key: 'number', label: t.nav.proformas, flex: 1.4, cell: (p) => p.number },
          { key: 'customer', label: t.proformas.customer, flex: 2, cell: (p) => p.company_name || p.customer_name },
          { key: 'issued', label: t.proformas.issued, cell: (p) => date(p.issued_at) },
          { key: 'valid', label: t.proformas.validUntil, cell: (p) => date(p.valid_until) },
          { key: 'by', label: t.proformas.issuedBy, flex: 1.4, cell: (p) => p.issued_by_name },
          { key: 'total', label: t.common.total, right: true, cell: (p) => money(p.total) },
          { key: 'status', label: t.common.status, cell: badge },
        ]}
        row={(p) => (
          <Row
            key={p.id}
            title={p.company_name || p.customer_name}
            subtitle={`${p.number} · ${date(p.issued_at)} · ${p.issued_by_name}`}
            value={moneyShort(p.total)}
            badge={badge(p)}
            onPress={() => open(p)}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
    </Screen>
  );
}
