import { ActivityIndicator, Text, View } from 'react-native';

import { useApi, useOnline, type Dashboard } from '../../src/api/hooks';
import { useUser } from '../../src/auth/AuthProvider';
import { dateTime, money, moneyShort, qty, qtyShort } from '../../src/format';
import { fill, useI18n } from '../../src/i18n';
import { color, space, type } from '../../src/theme';
import { Banner, Button, Screen, Stat } from '../../src/ui/kit';

export default function DashboardScreen() {
  const { t } = useI18n();
  const user = useUser();
  const online = useOnline();
  const q = useApi<Dashboard>('/dashboard');
  const d = q.data;
  const D = t.dashboard;

  const stats: { label: string; value: string; full: string; detail?: string }[] = [];
  if (d) {
    const add = (label: string, value: string | number | undefined, detail?: string, isMoney = true) => {
      if (value !== undefined) stats.push({ label, value: isMoney ? moneyShort(value) : qtyShort(value), full: isMoney ? money(value) : qty(value), detail });
    };
    add(D.salesToday, d.sales_today, d.invoices_today !== undefined ? fill(D.invoicesToday, { count: d.invoices_today }) : undefined);
    add(D.salesMonth, d.sales_month);
    add(D.paymentsMonth, d.payments_month);
    add(D.expensesMonth, d.expenses_month);
    add(D.grossProfitMonth, d.gross_profit_month);
    add(D.netProfitMonth, d.net_profit_month);
    add(user.role === 'CUSTOMER' ? D.yourDebt : D.customerDebt, d.customer_debt);
    add(D.openInvoices, d.open_invoices, undefined, false);
    add(D.lowStock, d.low_stock_products, undefined, false);
    add(D.drafts, d.draft_sales, undefined, false);
    add(D.pendingDiscounts, d.pending_discounts, undefined, false);
    add(D.proformasMonth, d.proformas_month, undefined, false);
    add(D.proformasOpen, d.proformas_open, undefined, false);
    add(D.proformasConverted, d.proformas_converted_month, undefined, false);
  }

  return (
    <Screen title={D.title}>
      <Text style={[type.body, { color: color.muted, marginTop: -space.sm }]}>
        {user.full_name} · {t.roles[user.role]}
      </Text>
      {!online && d ? <Banner tone="warning">{t.common.offline}</Banner> : null}
      {q.isPending ? (
        <ActivityIndicator color={color.brand} />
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
