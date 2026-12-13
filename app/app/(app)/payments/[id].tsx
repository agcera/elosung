import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator } from 'react-native';

import { useAction, useApi } from '../../../src/api/hooks';
import type { Payment } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { Attachments, canSeeAttachments } from '../../../src/ui/Attachments';
import { dateTime, money } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { color } from '../../../src/theme';
import { Badge, ErrorRetry, KV, ReasonDialog, Row, Section, statusTone, Toolbar } from '../../../src/ui/data';
import { Banner, Button, Screen } from '../../../src/ui/kit';

export default function PaymentScreen() {
  const { id, upload_failed } = useLocalSearchParams<{ id: string; upload_failed?: string }>();
  const { t } = useI18n();
  const user = useUser();
  const router = useRouter();
  const payment = useApi<Payment>(`/payments/${id}`);
  const reverse = useAction<{ reason: string }>('POST', `/payments/${id}/reverse`);
  const [reversing, setReversing] = useState(false);
  const p = payment.data;
  if (!p) {
    return (
      <Screen title={t.payments.title} back="/payments">
        {payment.isError ? <ErrorRetry error={payment.error} onRetry={() => payment.refetch()} /> : <ActivityIndicator color={color.brand} />}
      </Screen>
    );
  }
  return (
    <Screen title={p.number} back="/payments">
      <Section>
        <Badge label={t.status[p.status]} tone={statusTone(p.status)} />
        <KV label={t.sales.customer} value={p.customer_name} />
        <KV label={t.common.amount} value={money(p.amount)} strong />
        <KV label={t.payments.method} value={t.methods[p.method]} />
        {p.external_ref ? <KV label={t.payments.reference} value={p.external_ref} /> : null}
        <KV label={t.payments.paidAt} value={dateTime(p.paid_at)} />
        <KV label={t.common.store} value={p.store_name} />
        <KV label={t.payments.recordedBy} value={p.recorded_by_name} />
        {p.notes ? <KV label={t.common.notes} value={p.notes} /> : null}
        {p.reversal_reason ? <Banner tone="danger">{fill(t.sales.reversedBecause, { reason: p.reversal_reason })}</Banner> : null}
      </Section>
      <Section title={t.payments.allocation}>
        {p.allocations.map((a) => (
          <Row key={a.sale_id} title={a.invoice_number} value={money(a.amount)} onPress={() => router.push(`/sales/${a.sale_id}`)} />
        ))}
      </Section>
      {upload_failed ? <Banner tone="warning">{t.payments.uploadFailed}</Banner> : null}
      {canSeeAttachments(user, [p.store_id]) ? <Attachments owner="payments" id={p.id} /> : null}
      {p.status === 'POSTED' && user.role === 'ADMIN' ? (
        <Toolbar>
          <Button variant="danger" label={t.payments.reverse} onPress={() => setReversing(true)} />
        </Toolbar>
      ) : null}
      <ReasonDialog
        visible={reversing}
        title={t.payments.reverse}
        intro={t.payments.reverseIntro}
        confirmLabel={t.payments.reverse}
        busy={reverse.isPending}
        error={reverse.error}
        onClose={() => setReversing(false)}
        onConfirm={(reason) => reverse.mutate({ reason }, { onSuccess: () => setReversing(false) })}
      />
    </Screen>
  );
}
