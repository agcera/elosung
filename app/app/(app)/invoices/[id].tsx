import { useLocalSearchParams } from 'expo-router';
import { ActivityIndicator } from 'react-native';

import { useUser } from '../../../src/auth/AuthProvider';
import { useApi } from '../../../src/api/hooks';
import { Attachments, canSeeAttachments } from '../../../src/ui/Attachments';
import type { Sale } from '../../../src/api/types';
import { useI18n } from '../../../src/i18n';
import { color } from '../../../src/theme';
import { ErrorRetry, Toolbar } from '../../../src/ui/data';
import { Screen } from '../../../src/ui/kit';
import { InvoicePdfButton, SaleDebt, SaleHeader, SaleLines, SaleTotals } from '../../../src/ui/SaleView';

export default function InvoiceScreen() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { t } = useI18n();
  const sale = useApi<Sale>(`/sales/${id}`);
  const user = useUser();
  const s = sale.data;
  return (
    <Screen title={s?.number ?? t.sales.invoice} back="/invoices">
      {s ? (
        <>
          <SaleHeader sale={s} />
          <SaleLines sale={s} />
          <SaleTotals sale={s} />
          <SaleDebt sale={s} />
          <Toolbar>
            <InvoicePdfButton sale={s} />
          </Toolbar>
          {canSeeAttachments(user, [s.store_id]) ? <Attachments owner="sales" id={s.id} /> : null}
        </>
      ) : sale.isError ? (
        <ErrorRetry error={sale.error} onRetry={() => sale.refetch()} />
      ) : (
        <ActivityIndicator color={color.brand} />
      )}
    </Screen>
  );
}
