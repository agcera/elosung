import { useState } from 'react';
import { ActivityIndicator, ScrollView, Text, View } from 'react-native';

import { qs } from '../../src/api/client';
import { saveFile } from '../../src/api/files';
import { useApi } from '../../src/api/hooks';
import type { ReportColumn, ReportData } from '../../src/api/types';
import { useUser } from '../../src/auth/AuthProvider';
import { money, qty } from '../../src/format';
import { useI18n } from '../../src/i18n';
import { color, radius, space, type } from '../../src/theme';
import { ActionError, ErrorRetry, Section, Segmented, Toolbar } from '../../src/ui/data';
import { DateField, isDate, monthStart, StoreSelect, today } from '../../src/ui/form';
import { Button, Screen } from '../../src/ui/kit';
import { RoleGate } from '../../src/ui/SectionStack';

type Kind = 'sales' | 'profit' | 'expenses' | 'payments' | 'stock' | 'debts' | 'purchases' | 'proformas' | 'marketing' | 'stores';
type Group = 'day' | 'product' | 'store' | 'customer' | 'seller' | 'supplier' | 'marketer' | 'status';

/** Mirrors the API: which reports take a period, a store, and which groupings. */
const SPEC: Record<Kind, { period: boolean; store: boolean; groups: Group[]; adminOnly?: boolean }> = {
  sales: { period: true, store: true, groups: ['day', 'product', 'store', 'customer', 'seller'] },
  profit: { period: true, store: true, groups: ['store', 'day', 'product'], adminOnly: true },
  expenses: { period: true, store: true, groups: [] },
  payments: { period: true, store: true, groups: [] },
  stock: { period: false, store: true, groups: [] },
  debts: { period: false, store: false, groups: [] },
  purchases: { period: true, store: false, groups: ['supplier', 'product', 'day'], adminOnly: true },
  proformas: { period: true, store: false, groups: ['marketer', 'status', 'customer'], adminOnly: true },
  marketing: { period: true, store: false, groups: [], adminOnly: true },
  stores: { period: true, store: false, groups: [], adminOnly: true },
};

export default function ReportsScreen() {
  const { t, lang } = useI18n();
  const user = useUser();
  const admin = user.role === 'ADMIN';
  const kinds = (Object.keys(SPEC) as Kind[]).filter((k) => admin || !SPEC[k].adminOnly);
  const [kind, setKind] = useState<Kind>('sales');
  const [from, setFrom] = useState(monthStart());
  const [to, setTo] = useState(today());
  const [store, setStore] = useState('');
  const [group, setGroup] = useState<Group>('day');
  const [shown, setShown] = useState<string | null>(null);
  const [fileErr, setFileErr] = useState<unknown>(null);
  const [busy, setBusy] = useState<'xlsx' | 'pdf' | null>(null);
  const spec = SPEC[kind];

  const params = (format?: 'xlsx' | 'pdf') =>
    qs({
      from: spec.period ? from : undefined,
      to: spec.period ? to : undefined,
      store_id: spec.store && admin ? store : undefined,
      group_by: spec.groups.length ? (spec.groups.includes(group) ? group : spec.groups[0]) : undefined,
      format,
      lang: format ? lang : undefined,
    });
  const valid = !spec.period || (isDate(from) && isDate(to));
  const report = useApi<ReportData>(shown);

  const download = async (format: 'xlsx' | 'pdf') => {
    setFileErr(null);
    setBusy(format);
    try {
      await saveFile(`/reports/${kind}${params(format)}`, `${kind}-${spec.period ? `${from}_${to}` : today()}.${format}`);
    } catch (e) {
      setFileErr(e);
    } finally {
      setBusy(null);
    }
  };

  return (
    <RoleGate route="reports">
      <Screen title={t.reports.title}>
        <Section>
          <Segmented
            label={t.reports.report}
            value={kind}
            options={kinds.map((k) => ({ value: k, label: t.reports.kinds[k] }))}
            onChange={(k) => {
              setKind(k);
              setShown(null);
            }}
          />
          {spec.period ? (
            <>
              <DateField label={t.common.from} value={from} onChange={setFrom} />
              <DateField label={t.common.to} value={to} onChange={setTo} />
            </>
          ) : null}
          {spec.store && admin ? <StoreSelect allowAll value={store} onChange={setStore} /> : null}
          {spec.groups.length ? (
            <Segmented
              label={t.reports.groupBy}
              value={spec.groups.includes(group) ? group : spec.groups[0]}
              options={spec.groups.map((g) => ({ value: g, label: t.reports.groups[g] }))}
              onChange={setGroup}
            />
          ) : null}
          <Toolbar>
            <Button label={t.reports.run} disabled={!valid} onPress={() => setShown(`/reports/${kind}${params()}`)} />
            <Button variant="secondary" label={t.common.downloadXlsx} disabled={!valid} busy={busy === 'xlsx'} onPress={() => download('xlsx')} />
            <Button variant="secondary" label={t.common.downloadPdf} disabled={!valid} busy={busy === 'pdf'} onPress={() => download('pdf')} />
          </Toolbar>
          <ActionError error={fileErr} />
        </Section>
        {shown ? (
          report.data ? (
            <ReportTable data={report.data} />
          ) : report.isError ? (
            <ErrorRetry error={report.error} onRetry={() => report.refetch()} />
          ) : (
            <ActivityIndicator color={color.brand} />
          )
        ) : null}
      </Screen>
    </RoleGate>
  );
}

function cell(col: ReportColumn, v: string | number | null | undefined): string {
  if (v === null || v === undefined || v === '') return '';
  if (col.kind === 'money') return money(v);
  if (col.kind === 'qty') return qty(v);
  return String(v);
}

function ReportTable({ data }: { data: ReportData }) {
  const { t, lang } = useI18n();
  if (!data.rows.length) return <Text style={[type.body, { color: color.muted }]}>{t.reports.noRows}</Text>;
  const right = (c: ReportColumn) => c.kind !== 'text';
  const width = (c: ReportColumn) => (c.kind === 'text' ? 180 : 120);
  const line = (key: string, values: Record<string, string | number | null>, bold = false) => (
    <View key={key} style={{ flexDirection: 'row', borderBottomWidth: 1, borderBottomColor: color.border }}>
      {data.columns.map((c) => (
        <Text
          key={c.key}
          style={[
            type.body,
            {
              width: width(c),
              padding: space.sm,
              color: color.ink,
              textAlign: right(c) ? 'right' : 'left',
              fontWeight: bold ? '700' : '400',
              fontVariant: ['tabular-nums'],
            },
          ]}
        >
          {cell(c, values[c.key])}
        </Text>
      ))}
    </View>
  );
  return (
    <ScrollView horizontal style={{ borderWidth: 1, borderColor: color.border, borderRadius: radius.md, backgroundColor: color.surface }}>
      <View>
        <View style={{ flexDirection: 'row', backgroundColor: color.brandTint }}>
          {data.columns.map((c) => (
            <Text key={c.key} style={[type.label, { width: width(c), padding: space.sm, color: color.brandDark, textAlign: right(c) ? 'right' : 'left' }]}>
              {lang === 'rw' ? c.label_rw : c.label_en}
            </Text>
          ))}
        </View>
        {data.rows.map((r, i) => line(String(i), r))}
        {line('totals', { ...data.totals, [data.columns[0].key]: data.totals[data.columns[0].key] ?? t.common.total }, true)}
      </View>
    </ScrollView>
  );
}
