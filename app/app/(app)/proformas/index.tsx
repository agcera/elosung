import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs } from '../../../src/api/client';
import { useList, useSearchTerm } from '../../../src/api/hooks';
import type { ProformaStatus, ProformaSummary } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { date, moneyShort } from '../../../src/format';
import { useI18n } from '../../../src/i18n';
import { Badge, ListBody, Pager, Row, Segmented, statusTone } from '../../../src/ui/data';
import { Button, Field, Screen } from '../../../src/ui/kit';

const STATUSES: ProformaStatus[] = ['PENDING', 'PARTIALLY_CONVERTED', 'CONVERTED', 'EXPIRED', 'CANCELLED'];

export default function ProformasScreen() {
  const { t } = useI18n();
  const user = useUser();
  const router = useRouter();
  const [q, setQ] = useState('');
  const search = useSearchTerm(q);
  const [status, setStatus] = useState<ProformaStatus | ''>('');
  const [page, setPage] = useState(1);
  const list = useList<ProformaSummary>(`/proformas${qs({ q: search, status, page, per_page: 25 })}`);

  return (
    <Screen
      title={t.proformas.title}
      actions={user.role === 'MARKETER' ? <Button label={t.proformas.new} onPress={() => router.push('/proformas/new')} /> : undefined}
    >
      <Field
        label={t.common.search}
        value={q}
        onChangeText={(v) => {
          setQ(v);
          setPage(1);
        }}
        autoCorrect={false}
      />
      <Segmented<ProformaStatus | ''>
        label={t.common.status}
        value={status}
        options={[{ value: '', label: t.common.all }, ...STATUSES.map((s) => ({ value: s, label: t.status[s] }))]}
        onChange={(v) => {
          setStatus(v);
          setPage(1);
        }}
      />
      <ListBody
        query={list}
        items={list.data?.items}
        empty={q || status ? t.common.noMatch : t.common.empty}
        render={(p) => (
          <Row
            key={p.id}
            title={`${p.number} · ${p.company_name || p.customer_name}`}
            subtitle={[date(p.issued_at), user.role === 'MARKETER' ? null : p.marketer_name].filter(Boolean).join(' · ')}
            value={moneyShort(p.total)}
            badge={<Badge label={t.status[p.status]} tone={statusTone(p.status)} />}
            onPress={() => router.push(`/proformas/${p.id}`)}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
    </Screen>
  );
}
