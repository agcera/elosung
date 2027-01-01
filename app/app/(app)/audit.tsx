import { useState } from 'react';
import { Text, View } from 'react-native';

import { qs } from '../../src/api/client';
import { useApi } from '../../src/api/hooks';
import type { AuditEntry, Page } from '../../src/api/types';
import { dateTime } from '../../src/format';
import { useI18n } from '../../src/i18n';
import { color, font, radius, space, type } from '../../src/theme';
import { Badge, FilterBar, KV, Pager, Row, Sheet, TableList, type Tone } from '../../src/ui/data';
import { dateRange, rangeOk, SelectField, today } from '../../src/ui/form';
import { GroupTabs } from '../../src/ui/GroupTabs';
import { Screen } from '../../src/ui/kit';
import { changedFields } from '../../src/ui/audit';
import { RoleGate } from '../../src/ui/SectionStack';

type Action = '' | 'INSERT' | 'UPDATE' | 'DELETE';

const tones: Record<Exclude<Action, ''>, Tone> = { INSERT: 'success', UPDATE: 'info', DELETE: 'danger' };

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
    rangeOk(from, to) ? `/audit${qs({ from, to, table, action, page, per_page: 25 })}` : null,
  );
  const tables = useApi<string[]>('/audit/tables');
  const change = <T,>(fn: (v: T) => void) => (v: T) => {
    fn(v);
    setPage(1);
  };
  const label = (a: string) => t.audit.actions[a as Exclude<Action, ''>] ?? a;

  return (
    <RoleGate route="audit">
      <Screen title={t.audit.title}>
        <GroupTabs route="audit" />
        <FilterBar>
          {dateRange(t, { from, to, onFrom: change(setFrom), onTo: change(setTo) })}
          <SelectField
            label={t.audit.table}
            value={table}
            options={[{ value: '', label: t.common.all }, ...(tables.data ?? []).map((n) => ({ value: n, label: n }))]}
            onChange={change(setTable)}
          />
          <SelectField<Action>
            label={t.audit.action}
            value={action}
            options={[{ value: '', label: t.common.all }, ...(['INSERT', 'UPDATE', 'DELETE'] as const).map((a) => ({ value: a, label: label(a) }))]}
            onChange={change(setAction)}
          />
        </FilterBar>
        <TableList
          query={list}
          items={list.data?.items}
          keyOf={(e) => e.id}
          onPress={setOpen}
          empty={{ icon: 'audit', ...t.empty.audit }}
          filtered={!!(table || action)}
          columns={[
            { key: 'when', label: t.audit.when, flex: 1.2, cell: (e) => dateTime(e.occurred_at) },
            { key: 'table', label: t.audit.table, flex: 1.2, cell: (e) => e.table_name },
            { key: 'action', label: t.audit.action, flex: 0.8, cell: (e) => label(e.action) },
            { key: 'who', label: t.audit.who, flex: 1.4, cell: (e) => e.actor_name ?? t.audit.system },
            { key: 'record', label: t.audit.record, flex: 2, cell: (e) => e.row_id ?? '—' },
          ]}
          row={(e) => (
            <Row
              key={e.id}
              title={e.table_name}
              subtitle={`${e.actor_name ?? t.audit.system} · ${dateTime(e.occurred_at)}`}
              badge={<Badge label={label(e.action)} tone={tones[e.action as Exclude<Action, ''>]} />}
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
                    <Text style={{ fontFamily: font.semibold }}>{f.key}: </Text>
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
