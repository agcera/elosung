import { useLocalSearchParams } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator } from 'react-native';

import { useAction, useApi } from '../../../src/api/hooks';
import { useUser } from '../../../src/auth/AuthProvider';
import { Attachments, canSeeAttachments } from '../../../src/ui/Attachments';
import type { Transfer } from '../../../src/api/types';
import { dateTime, qty } from '../../../src/format';
import { useI18n } from '../../../src/i18n';
import { color } from '../../../src/theme';
import { Badge, ErrorRetry, KV, ReasonDialog, ReverseButton, Row, Section, statusTone, Toolbar } from '../../../src/ui/data';
import { localName } from '../../../src/ui/form';
import { Screen } from '../../../src/ui/kit';

export default function TransferScreen() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { t, lang } = useI18n();
  const transfer = useApi<Transfer>(`/transfers/${id}`);
  const user = useUser();
  const admin = user.role === 'ADMIN';
  const reverse = useAction<{ reason: string }>('POST', `/transfers/${id}/reverse`);
  const [reversing, setReversing] = useState(false);
  const x = transfer.data;
  if (!x) {
    return (
      <Screen title={t.transfers.title} back="/transfers">
        {transfer.isError ? <ErrorRetry error={transfer.error} onRetry={() => transfer.refetch()} /> : <ActivityIndicator color={color.brand} />}
      </Screen>
    );
  }
  return (
    <Screen title={x.number} back="/transfers">
      <Section>
        <Badge label={t.status[x.status]} tone={statusTone(x.status)} />
        <KV label={t.transfers.from} value={x.from_store_name} />
        <KV label={t.transfers.to} value={x.to_store_name} />
        <KV label={t.common.date} value={dateTime(x.posted_at)} />
        <KV label={t.common.qty} value={qty(x.total_qty)} strong />
        {x.notes ? <KV label={t.common.notes} value={x.notes} /> : null}
        {x.reversed_at ? <KV label={t.transfers.reversedAt} value={dateTime(x.reversed_at)} /> : null}
        {x.reversal_reason ? <KV label={t.transfers.reversalReason} value={x.reversal_reason} /> : null}
      </Section>
      <Section title={t.transfers.items}>
        {x.items.map((i) => (
          <Row key={i.batch_id} title={localName(lang, i)} subtitle={`${i.sku} · ${i.batch_no}`} value={qty(i.qty)} />
        ))}
      </Section>
      {canSeeAttachments(user, [x.from_store_id, x.to_store_id]) ? <Attachments owner="transfers" id={x.id} /> : null}
      {admin && x.status === 'POSTED' ? (
        <Toolbar>
          <ReverseButton label={t.transfers.reverse} blocked={x.reversal_block ? t.transfers.reverseBlocked : null} onPress={() => setReversing(true)} />
        </Toolbar>
      ) : null}
      <ReasonDialog
        visible={reversing}
        title={t.transfers.reverse}
        intro={t.transfers.reverseIntro}
        confirmLabel={t.transfers.reverse}
        busy={reverse.isPending}
        error={reverse.error}
        onClose={() => setReversing(false)}
        onConfirm={(reason) => reverse.mutate({ reason }, { onSuccess: () => setReversing(false) })}
      />
    </Screen>
  );
}
