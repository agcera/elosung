import { Linking, Text, View } from 'react-native';

import { useApi, useOnline, type Dashboard } from '../../src/api/hooks';
import type { AppBuild } from '../../src/api/types';
import { useUser } from '../../src/auth/AuthProvider';
import { date, dateTime, money, moneyShort, qty, qtyShort } from '../../src/format';
import { fill, useI18n } from '../../src/i18n';
import { color, space, type } from '../../src/theme';
import { CodeSearch } from '../../src/ui/CodeSearch';
import { ErrorRetry, Skeleton } from '../../src/ui/data';
import type { IconName } from '../../src/ui/icons';
import { Banner, Button, Card, Screen, Stat } from '../../src/ui/kit';

export default function DashboardScreen() {
  const { t } = useI18n();
  const user = useUser();
  const online = useOnline();
  const q = useApi<Dashboard>('/dashboard');
  const d = q.data;
  const D = t.dashboard;

  const stats: { label: string; value: string; full: string; detail?: string; icon: IconName }[] = [];
  if (d) {
    const add = (icon: IconName, label: string, value: string | number | undefined, detail?: string, isMoney = true) => {
      if (value !== undefined) stats.push({ icon, label, value: isMoney ? moneyShort(value) : qtyShort(value), full: isMoney ? money(value) : qty(value), detail });
    };
    add('sales', D.salesToday, d.sales_today, d.invoices_today !== undefined ? fill(D.invoicesToday, { count: d.invoices_today }) : undefined);
    add('sales', D.salesMonth, d.sales_month);
    add('payments', D.paymentsMonth, d.payments_month);
    add('expenses', D.expensesMonth, d.expenses_month);
    add('reports', D.grossProfitMonth, d.gross_profit_month);
    add('reports', D.netProfitMonth, d.net_profit_month);
    add('customers', user.role === 'CUSTOMER' ? D.yourDebt : D.customerDebt, d.customer_debt);
    add('sales', D.openInvoices, d.open_invoices, undefined, false);
    add('stock', D.lowStock, d.low_stock_products, undefined, false);
    add('sales', D.drafts, d.draft_sales, undefined, false);
    add('discounts', D.pendingDiscounts, d.pending_discounts, undefined, false);
    add('proformas', D.proformasMonth, d.proformas_month, undefined, false);
    add('proformas', D.proformasOpen, d.proformas_open, undefined, false);
    add('proformas', D.proformasConverted, d.proformas_converted_month, undefined, false);
  }

  return (
    <Screen title={D.title}>
      <Text style={[type.body, { color: color.muted, marginTop: -space.sm }]}>
        {user.full_name} · {t.roles[user.role]}
      </Text>
      <CodeSearch />
      {user.role !== 'CUSTOMER' ? <AndroidApp /> : null}
      {!online && d ? <Banner tone="warning">{t.common.offline}</Banner> : null}
      {q.isPending ? (
        <View style={{ flexDirection: 'row', flexWrap: 'wrap', gap: space.md }} accessibilityLabel={t.common.loading} accessibilityRole="progressbar">
          {Array.from({ length: 6 }, (_, i) => (
            <Card key={i} style={{ flexGrow: 1, flexBasis: 180, gap: space.sm }}>
              <Skeleton width="60%" height={12} />
              <Skeleton width="45%" height={26} />
            </Card>
          ))}
        </View>
      ) : q.isError && !d ? (
        <View style={{ gap: space.md, alignItems: 'flex-start' }}>
          <Banner tone="danger">{t.common.error}</Banner>
          <Button variant="secondary" label={t.common.retry} onPress={() => q.refetch()} />
        </View>
      ) : (
        <>
          <View style={{ flexDirection: 'row', flexWrap: 'wrap', gap: space.md }}>
            {stats.map((s) => (
              <Stat key={s.label} {...s} />
            ))}
          </View>
          {q.dataUpdatedAt ? (
            <Text style={[type.small, { color: color.muted }]}>
              {fill(t.common.updatedAt, { time: dateTime(new Date(q.dataUpdatedAt)) })}
            </Text>
          ) : null}
        </>
      )}
    </Screen>
  );
}

/** The newest Android build for staff; nothing shows before the first one. */
function AndroidApp() {
  const D = useI18n().t.dashboard;
  const q = useApi<AppBuild | null>('/app-builds/latest');
  const build = q.data;
  if (q.isError && !build) return <ErrorRetry error={q.error} onRetry={() => q.refetch()} />;
  if (!build) return null;
  const url = build.download_url;
  return (
    <Card style={{ flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', justifyContent: 'space-between', gap: space.md }}>
      <View style={{ flexShrink: 1, gap: 2 }}>
        <Text style={[type.label, { color: color.ink }]}>{D.androidApp}</Text>
        <Text style={[type.small, { color: color.muted }]}>
          {fill(D.androidVersion, { version: build.version, build: build.build_number, date: date(build.finished_at) })}
        </Text>
        {url ? null : <Text style={[type.small, { color: color.muted }]}>{D.androidExpired}</Text>}
      </View>
      {url ? <Button variant="secondary" label={D.androidDownload} onPress={() => Linking.openURL(url)} /> : null}
    </Card>
  );
}
