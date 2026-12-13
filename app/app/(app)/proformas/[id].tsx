import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator } from 'react-native';

import { useAction, useApi } from '../../../src/api/hooks';
import type { Proforma } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { date, money, qty } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { color } from '../../../src/theme';
import { ActionError, Badge, ErrorRetry, KV, ReasonDialog, Row, Section, statusTone, Toolbar } from '../../../src/ui/data';
import { localName } from '../../../src/ui/form';
import { Button, Screen } from '../../../src/ui/kit';
import { usePdf } from '../../../src/ui/SaleView';

export default function ProformaScreen() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { t } = useI18n();
  const one = useApi<Proforma>(`/proformas/${id}`);
  const p = one.data;
  if (!p) {
    return (
      <Screen title={t.proformas.title} back="/proformas">
        {one.isError ? <ErrorRetry error={one.error} onRetry={() => one.refetch()} /> : <ActivityIndicator color={color.brand} />}
      </Screen>
    );
  }
  return (
    <Screen title={p.number} back="/proformas">
      <ProformaView proforma={p} />
    </Screen>
  );
}

function ProformaView({ proforma: p }: { proforma: Proforma }) {
  const { t, lang } = useI18n();
  const user = useUser();
  const router = useRouter();
  const [cancelling, setCancelling] = useState(false);
  const cancel = useAction<object, Proforma>('POST', `/proformas/${p.id}/cancel`);
  const pdf = usePdf(`/proformas/${p.id}/pdf`, `${p.number}.pdf`);
  const open = p.status === 'PENDING' || p.status === 'PARTIALLY_CONVERTED';
  const canCancel = p.status === 'PENDING' && (user.role === 'ADMIN' || (user.role === 'MARKETER' && user.id === p.marketer_id));
  const canSell = open && (user.role === 'ADMIN' || user.role === 'STORE_MANAGER');

  return (
    <>
      <Section>
        <Toolbar>
          <Badge label={t.status[p.status]} tone={statusTone(p.status)} />
        </Toolbar>
        <KV label={t.proformas.customer} value={p.company_name ? `${p.company_name} · ${p.customer_name}` : p.customer_name} />
        <KV label={t.customers.phone} value={p.customer_phone} />
        <KV label={t.proformas.issuedBy} value={p.marketer_name} />
        <KV label={t.proformas.issued} value={date(p.issued_at)} />
        <KV label={t.proformas.validUntil} value={date(p.valid_until)} />
        {p.notes ? <KV label={t.common.notes} value={p.notes} /> : null}
      </Section>
      <Section title={t.proformas.items}>
        {p.lines.map((l) => (
          <Row
            key={l.id}
            title={localName(lang, l)}
            subtitle={[
              `${qty(l.qty)} ${l.unit} × ${money(l.unit_price)}`,
              Number(l.shortage_at_issue) > 0 ? fill(t.proformas.shortage, { qty: `${qty(l.shortage_at_issue)} ${l.unit}` }) : null,
              Number(l.converted_qty) > 0 ? fill(t.proformas.remaining, { qty: `${qty(l.remaining_qty)} ${l.unit}` }) : null,
            ]
              .filter(Boolean)
              .join('\n')}
            value={money(l.line_total)}
          />
        ))}
        <KV label={t.common.total} value={money(p.total)} strong />
      </Section>
      {p.sales?.length ? (
        <Section title={t.proformas.sales}>
          {p.sales.map((s) => (
            <Row
              key={s.id}
              title={s.number ?? t.status.DRAFT}
              subtitle={`${s.store_name} · ${date(s.created_at)}`}
              value={money(s.total)}
              badge={<Badge label={t.status[s.status]} tone={statusTone(s.status)} />}
              onPress={() => router.push(`/sales/${s.id}`)}
            />
          ))}
        </Section>
      ) : null}
      <ActionError error={pdf.error} />
      <Toolbar>
        <Button variant="secondary" label={t.common.downloadPdf} busy={pdf.busy} onPress={pdf.run} />
        {canSell ? <Button label={t.proformas.toSale} onPress={() => router.push(`/sales/new?proforma=${p.id}`)} /> : null}
        {canCancel ? <Button variant="danger" label={t.proformas.cancel} onPress={() => setCancelling(true)} /> : null}
      </Toolbar>
      <ReasonDialog
        visible={cancelling}
        needsReason={false}
        title={t.proformas.cancel}
        intro={t.proformas.cancelIntro}
        confirmLabel={t.proformas.cancel}
        busy={cancel.isPending}
        error={cancel.error}
        onClose={() => setCancelling(false)}
        onConfirm={() => cancel.mutate({}, { onSuccess: () => setCancelling(false) })}
      />
    </>
  );
}
