import { useState } from 'react';
import { ActivityIndicator, ScrollView, Text, View } from 'react-native';

import { qs } from '../../src/api/client';
import { saveFile } from '../../src/api/files';
import { useApi } from '../../src/api/hooks';
import type { ReportColumn, ReportData } from '../../src/api/types';
import { useUser } from '../../src/auth/AuthProvider';
import { moneyShort, qtyShort } from '../../src/format';
import { useI18n } from '../../src/i18n';
import { color, font, radius, space, type } from '../../src/theme';
import { ActionError, ErrorRetry, Section, Segmented, Toolbar } from '../../src/ui/data';
import { DateField, isDate, monthStart, rangeOk, SelectField, StoreSelect, today, useStores } from '../../src/ui/form';
import { Button, FieldRow, Screen } from '../../src/ui/kit';
import { useLayoutKind } from '../../src/ui/layout';
import { RoleGate } from '../../src/ui/SectionStack';

type Kind = 'business' | 'sales' | 'profit' | 'expenses' | 'payments' | 'stock' | 'debts' | 'purchases' | 'proformas' | 'marketing';
type Group = 'day' | 'product' | 'store' | 'customer' | 'seller' | 'category' | 'method' | 'supplier' | 'issuer' | 'status';

/**
 * Mirrors the API: which groupings a report has, which of them cover a period (all by default;
 * the others are as of today), and whether it takes a store.
 */
const SPEC: Record<Kind, { groups: Group[]; period?: Group[]; store?: boolean; adminOnly?: boolean }> = {
  business: { store: true, groups: ['store', 'day'], adminOnly: true },
  sales: { store: true, groups: ['day', 'product', 'store', 'customer', 'seller'] },
  profit: { store: true, groups: ['store', 'day', 'product'], adminOnly: true },
  expenses: { store: true, groups: ['category', 'day', 'store'] },
  payments: { store: true, groups: ['method', 'day', 'store', 'customer'] },
  stock: { store: true, groups: ['product', 'day'], period: ['day'] },
  debts: { groups: ['customer', 'day', 'store'], period: [] },
  purchases: { groups: ['supplier', 'product', 'day'], adminOnly: true },
  proformas: { groups: ['issuer', 'day', 'status', 'customer'], adminOnly: true },
  marketing: { groups: ['issuer', 'day'], adminOnly: true },
};

export default function ReportsScreen() {
  const { t, lang } = useI18n();
  const user = useUser();
  const admin = user.role === 'ADMIN';
  const kinds = (Object.keys(SPEC) as Kind[]).filter((k) => admin || !SPEC[k].adminOnly);
  const [kind, setKind] = useState<Kind>(admin ? 'business' : 'sales');
  const [from, setFrom] = useState(monthStart());
  const [to, setTo] = useState(today());
  const [store, setStore] = useState('');
  const [group, setGroup] = useState<Group>(SPEC[kind].groups[0]);
  const [shown, setShown] = useState<string | null>(null);
  const [fileErr, setFileErr] = useState<unknown>(null);
  const [busy, setBusy] = useState<'xlsx' | 'pdf' | null>(null);
  const KindPicker = useLayoutKind() === 'phone' ? SelectField<Kind> : Segmented<Kind>;
  const spec = SPEC[kind];
  const period = (spec.period ?? spec.groups).includes(group);

  const params = (format?: 'xlsx' | 'pdf') =>
    qs({
      from: period ? from : undefined,
      to: period ? to : undefined,
      store_id: spec.store && admin ? store : undefined,
      group_by: group,
      format,
      lang: format ? lang : undefined,
    });
  const valid = !period || rangeOk(from, to);
  const report = useApi<ReportData>(shown);

  const download = async (format: 'xlsx' | 'pdf') => {
    setFileErr(null);
    setBusy(format);
    try {
      await saveFile(`/reports/${kind}${params(format)}`, `${kind}-${group}-${period ? `${from}_${to}` : today()}.${format}`);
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
          <KindPicker
            label={t.reports.report}
            value={kind}
            options={kinds.map((k) => ({ value: k, label: t.reports.kinds[k] }))}
            onChange={(k) => {
              setKind(k);
              setGroup(SPEC[k].groups.includes(group) ? group : SPEC[k].groups[0]);
              setShown(null);
            }}
          />
          <FieldRow min={140}>
            <SelectField label={t.reports.groupBy} value={group} options={spec.groups.map((g) => ({ value: g, label: t.reports.groups[g] }))} onChange={setGroup} />
            {period ? <DateField label={t.common.from} value={from} onChange={setFrom} max={isDate(to) ? to : today()} /> : null}
            {period ? <DateField label={t.common.to} value={to} onChange={setTo} min={isDate(from) ? from : undefined} max={today()} /> : null}
            {spec.store && admin ? <StoreSelect allowAll value={store} onChange={setStore} /> : null}
          </FieldRow>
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
  if (col.kind === 'money') return moneyShort(v, 1e3);
  if (col.kind === 'qty') return qtyShort(v, 1e3);
  return String(v);
}

function ReportTable({ data }: { data: ReportData }) {
  const { t, lang } = useI18n();
  const mainStore = useStores().data?.find((s) => s.store_type === 'MAIN')?.name;
  const [room, setRoom] = useState(0);
  if (!data.rows.length) return <Text style={[type.body, { color: color.muted }]}>{t.reports.noRows}</Text>;
  const right = (c: ReportColumn) => c.kind !== 'text';
  const least = (c: ReportColumn) => (c.kind === 'text' ? 150 : 92);
  const total = data.columns.reduce((sum, c) => sum + least(c), 0);
  // Spare room is shared out, so a narrow report still fills the card.
  const width = (c: ReportColumn) => least(c) * Math.max(1, room / total);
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
              color: c.key === 'store' && values[c.key] === mainStore ? color.mainStore : color.ink,
              textAlign: right(c) ? 'right' : 'left',
              fontFamily: bold ? font.bold : font.body,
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
    <View style={{ gap: space.sm }}>
      {room > 0 && total > room ? <Text style={[type.small, { color: color.muted }]}>{t.reports.scroll}</Text> : null}
      <View style={{ borderWidth: 1, borderColor: color.border, borderRadius: radius.md, overflow: 'hidden', backgroundColor: color.surface }}>
        <ScrollView horizontal onLayout={(e) => setRoom(Math.floor(e.nativeEvent.layout.width))}>
          <View>
            <View style={{ flexDirection: 'row', alignItems: 'flex-end', backgroundColor: color.brandTint }}>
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
      </View>
    </View>
  );
}
