import { useState } from 'react';
import { Text, View } from 'react-native';

import { qs } from '../../src/api/client';
import { useApi } from '../../src/api/hooks';
import type { AuditEntry, Page } from '../../src/api/types';
import { dateTime } from '../../src/format';
import { useI18n } from '../../src/i18n';
import { color, radius, space, type } from '../../src/theme';
import { KV, ListBody, Pager, Row, Section, Segmented, Sheet } from '../../src/ui/data';
import { DateField, isDate, PickField, today } from '../../src/ui/form';
import { Button, Screen } from '../../src/ui/kit';
import { changedFields } from '../../src/ui/audit';
import { RoleGate } from '../../src/ui/SectionStack';

type Action = '' | 'INSERT' | 'UPDATE' | 'DELETE';

const show = (v: unknown) => (v === undefined ? '' : v === null ? '—' : typeof v === 'string' ? v : JSON.stringify(v));

export default function AuditScreen() {
  const { t } = useI18n();
  const [from, setFrom] = useState(today(-7));
  const [to, setTo] = useState(today());
  const [table, setTable] = useState('');
  const [action, setAction] = useState<Action>('');
  const [page, setPage] = useState(1);
  const [open, setOpen] = useState<AuditEntry | null>(null);
  const list = useApi<Page<AuditEntry>>(
    isDate(from) && isDate(to) ? `/audit${qs({ from, to, table, action, page, per_page: 25 })}` : null,
  );
  const change = <T,>(fn: (v: T) => void) => (v: T) => {
    fn(v);
    setPage(1);
  };
  const label = (a: string) => t.audit.actions[a as Exclude<Action, ''>] ?? a;

  return (
    <RoleGate route="audit">
      <Screen title={t.audit.title}>
        <Section>
          <DateField label={t.common.from} value={from} onChange={change(setFrom)} />
          <DateField label={t.common.to} value={to} onChange={change(setTo)} />
          <PickField<string>
            label={t.audit.table}
            display={table || t.common.all}
            path={() => '/audit/tables'}
            title={(n) => n}
            onPick={change(setTable)}
          />
          {table ? <Button variant="ghost" label={t.common.all} onPress={() => change(setTable)('')} /> : null}
          <Segmented<Action>
            label={t.audit.action}
            value={action}
            options={[{ value: '', label: t.common.all }, ...(['INSERT', 'UPDATE', 'DELETE'] as const).map((a) => ({ value: a, label: label(a) }))]}
            onChange={change(setAction)}
          />
        </Section>
        <ListBody
          query={list}
          items={list.data?.items}
          render={(e) => (
            <Row
              key={e.id}
              title={`${e.table_name} · ${label(e.action)}`}
              subtitle={[dateTime(e.occurred_at), e.actor_name ?? t.audit.system, e.row_id].filter(Boolean).join(' · ')}
              onPress={() => setOpen(e)}
            />
          )}
        />
        {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
        <Sheet visible={!!open} title={open ? `${open.table_name} · ${label(open.action)}` : ''} onClose={() => setOpen(null)}>
          {open ? (
            <View style={{ gap: space.sm }}>
              <KV label={t.audit.when} value={dateTime(open.occurred_at)} />
              <KV label={t.audit.who} value={open.actor_name ?? t.audit.system} />
              {open.row_id ? <KV label={t.audit.record} value={open.row_id} /> : null}
              {open.ip_address ? <KV label={t.audit.ip} value={open.ip_address} /> : null}
              <View style={{ borderWidth: 1, borderColor: color.border, borderRadius: radius.md, padding: space.md, gap: space.xs }}>
                {changedFields(open).map((f) => (
                  <Text key={f.key} style={[type.small, { color: color.ink }]}>
                    <Text style={{ fontWeight: '600' }}>{f.key}: </Text>
                    {open.action === 'UPDATE' ? `${show(f.before)} → ${show(f.after)}` : show(f.after ?? f.before)}
                  </Text>
                ))}
              </View>
            </View>
          ) : null}
        </Sheet>
      </Screen>
    </RoleGate>
  );
}
