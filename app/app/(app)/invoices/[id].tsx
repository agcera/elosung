import { useLocalSearchParams } from 'expo-router';
import { ActivityIndicator } from 'react-native';

import { useApi } from '../../../src/api/hooks';
import type { Sale } from '../../../src/api/types';
import { useI18n } from '../../../src/i18n';
import { color } from '../../../src/theme';
import { ErrorRetry, Toolbar } from '../../../src/ui/data';
import { Screen } from '../../../src/ui/kit';
import { InvoicePdfButton, SaleHeader, SaleLines, SaleTotals } from '../../../src/ui/SaleView';

export default function InvoiceScreen() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { t } = useI18n();
  const sale = useApi<Sale>(`/sales/${id}`);
  const s = sale.data;
  return (
    <Screen title={s?.number ?? t.sales.invoice} back="/invoices">
      {s ? (
        <>
          <SaleHeader sale={s} />
          <SaleLines sale={s} />
          <SaleTotals sale={s} />
          <Toolbar>
            <InvoicePdfButton sale={s} />
          </Toolbar>
        </>
      ) : sale.isError ? (
        <ErrorRetry error={sale.error} onRetry={() => sale.refetch()} />
      ) : (
        <ActivityIndicator color={color.brand} />
      )}
    </Screen>
  );
}
