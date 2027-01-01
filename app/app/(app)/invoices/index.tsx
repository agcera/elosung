import { useRouter } from 'expo-router';
import { ActivityIndicator } from 'react-native';

import { useApi } from '../../../src/api/hooks';
import type { Statement } from '../../../src/api/types';
import { date, moneyShort } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { color } from '../../../src/theme';
import { Badge, EmptyState, ErrorRetry, KV, Row, Section, statusTone } from '../../../src/ui/data';
import { today } from '../../../src/ui/form';
import { Banner, Screen } from '../../../src/ui/kit';

/** The signed-in customer's invoices and what they still owe. */
export default function InvoicesScreen() {
  const { t } = useI18n();
  const router = useRouter();
  const statement = useApi<Statement>('/me/statement');
  const s = statement.data;
  return (
    <Screen title={t.nav.invoices}>
      {s ? (
        <>
          <Section>
            <KV label={t.dashboard.yourDebt} value={moneyShort(s.debt)} strong tone={Number(s.debt) > 0 ? 'danger' : undefined} />
            {Number(s.debt) === 0 ? <Banner tone="success">{t.customers.noDebt}</Banner> : null}
          </Section>
          <Section title={t.customers.statement}>
            {s.invoices.length ? (
              s.invoices.map((i) => (
                <Row
                  key={i.sale_id}
                  title={i.number}
                  subtitle={[
                    date(i.posted_at),
                    Number(i.balance) > 0 && i.next_due
                      ? fill(i.next_due < today() ? t.customers.overdueSince : t.customers.dueOn, { date: date(i.next_due) })
                      : null,
                  ]
                    .filter(Boolean)
                    .join(' · ')}
                  value={moneyShort(i.balance)}
                  detail={`${t.common.total} ${moneyShort(i.total)}`}
                  badge={<Badge label={t.status[i.payment_state as 'UNPAID'] ?? i.payment_state} tone={statusTone(i.payment_state)} />}
                  onPress={() => router.push(`/invoices/${i.sale_id}`)}
                />
              ))
            ) : (
              <EmptyState icon="sales" {...t.empty.invoices} />
            )}
          </Section>
        </>
      ) : statement.isError ? (
        <ErrorRetry error={statement.error} onRetry={() => statement.refetch()} />
      ) : (
        <ActivityIndicator color={color.brand} />
      )}
    </Screen>
  );
}
