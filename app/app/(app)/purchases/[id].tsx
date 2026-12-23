import { useLocalSearchParams } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator } from 'react-native';

import { saveFile } from '../../../src/api/files';
import { useAction, useApi } from '../../../src/api/hooks';
import type { Purchase } from '../../../src/api/types';
import { date, dateTime, money, qty } from '../../../src/format';
import { useI18n } from '../../../src/i18n';
import { color } from '../../../src/theme';
import { ActionError, Badge, ErrorRetry, KV, ReasonDialog, ReverseButton, Row, Section, statusTone, Toolbar } from '../../../src/ui/data';
import { localName } from '../../../src/ui/form';
import { Button, Screen } from '../../../src/ui/kit';
import { Attachments } from '../../../src/ui/Attachments';

export default function PurchaseScreen() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { t, lang } = useI18n();
  const purchase = useApi<Purchase>(`/purchases/${id}`);
  const reverse = useAction<{ reason: string }>('POST', `/purchases/${id}/reverse`);
  const [reversing, setReversing] = useState(false);
  const [fileErr, setFileErr] = useState<unknown>(null);
  const [downloading, setDownloading] = useState(false);
  const p = purchase.data;

  if (!p) {
    return (
      <Screen title={t.purchases.title} back="/purchases">
        {purchase.isError ? <ErrorRetry error={purchase.error} onRetry={() => purchase.refetch()} /> : <ActivityIndicator color={color.brand} />}
      </Screen>
    );
  }

  const labels = async () => {
    setFileErr(null);
    setDownloading(true);
    try {
      await saveFile(`/purchases/${p.id}/labels`, `${p.number ?? 'purchase'}-labels.pdf`);
    } catch (e) {
      setFileErr(e);
    } finally {
      setDownloading(false);
    }
  };

  return (
    <Screen title={p.number ?? t.purchases.title} back="/purchases">
      <Section>
        <Badge label={t.status[p.status]} tone={statusTone(p.status)} />
        <KV label={t.purchases.supplier} value={p.supplier_name} />
        <KV label={t.purchases.purchaseDate} value={date(p.purchase_date)} />
        {p.posted_at ? <KV label={t.status.POSTED} value={dateTime(p.posted_at)} /> : null}
        <KV label={t.purchases.totalCost} value={money(p.total_cost)} strong />
        {p.notes ? <KV label={t.common.notes} value={p.notes} /> : null}
      </Section>
      <Section title={t.purchases.items}>
        {p.items.map((b) => (
          <Row
            key={b.id}
            title={localName(lang, b)}
            subtitle={
              Number(b.extra_unit_cost) > 0
                ? `${t.purchases.unitCost}: ${money(b.unit_cost)} + ${t.purchases.extraCost}: ${money(b.extra_unit_cost)}`
                : `${t.purchases.unitCost}: ${money(b.unit_cost)}`
            }
            value={money(Number(b.qty_received) * Number(b.landed_unit_cost))}
            detail={`${qty(b.qty_received)} × ${money(b.landed_unit_cost)}`}
          />
        ))}
      </Section>
      <Attachments owner="purchases" id={p.id} />
      <ActionError error={fileErr} />
      <Toolbar>
        <Button variant="secondary" label={t.purchases.labels} busy={downloading} onPress={labels} />
        {p.status === 'POSTED' ? (
          <ReverseButton label={t.purchases.reverse} blocked={p.reversal_block ? t.purchases.reverseBlocked : null} onPress={() => setReversing(true)} />
        ) : null}
      </Toolbar>
      <ReasonDialog
        visible={reversing}
        title={t.purchases.reverse}
        intro={t.purchases.reverseIntro}
        confirmLabel={t.purchases.reverse}
        busy={reverse.isPending}
        error={reverse.error}
        onClose={() => setReversing(false)}
        onConfirm={(reason) => reverse.mutate({ reason }, { onSuccess: () => setReversing(false) })}
      />
    </Screen>
  );
}
