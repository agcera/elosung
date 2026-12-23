import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator, Text } from 'react-native';

import { useQueryClient } from '@tanstack/react-query';

import { qs } from '../../../src/api/client';
import { useAction, useApi } from '../../../src/api/hooks';
import type { Customer, Dec, Payment, Statement } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { date, money } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { color, type } from '../../../src/theme';
import { ActionError, Check, Section } from '../../../src/ui/data';
import { cents, dateProblem, dec, DateField, fromCents, isDecimal, NumField, PickField, StoreSelect, today } from '../../../src/ui/form';
import { PendingFiles, uploadAttachment, type PickedFile } from '../../../src/ui/Attachments';
import { Banner, Button, Field, FieldRow, Screen } from '../../../src/ui/kit';
import { checkPlan, PaymentParts, usePaymentPlan } from '../../../src/ui/PaymentParts';

export default function NewPaymentScreen() {
  const { customer: customerParam } = useLocalSearchParams<{ customer?: string }>();
  const { t } = useI18n();
  const user = useUser();
  const router = useRouter();
  const admin = user.role === 'ADMIN';
  const preset = useApi<Customer>(customerParam ? `/customers/${customerParam}` : null);
  const [picked, setPicked] = useState<Customer | null>(null);
  const customer = picked ?? preset.data ?? null;
  const statement = useApi<Statement>(customer ? `/customers/${customer.id}/statement` : null);
  const [plan, setPlan] = usePaymentPlan();
  const [proof, setProof] = useState<PickedFile[]>([]);
  const [uploading, setUploading] = useState(false);
  const qc = useQueryClient();
  const [paidOn, setPaidOn] = useState(today());
  const [notes, setNotes] = useState('');
  const [store, setStore] = useState('');
  const [auto, setAuto] = useState(true);
  const [alloc, setAlloc] = useState<Record<string, string>>({});
  const [tried, setTried] = useState(false);
  const record = useAction<object, { payments: Payment[]; remaining: Dec }>('POST', '/payments', { idempotent: true });

  const open = statement.data?.invoices.filter((i) => Number(i.balance) > 0) ?? [];
  const owed = customer && statement.data ? cents(statement.data.debt) : null;
  const checked = checkPlan(plan, owed);
  const allocated = open.reduce((sum, i) => sum + (isDecimal(alloc[i.sale_id] ?? '') ? cents(alloc[i.sale_id]) : 0), 0);
  const allocOk = auto || allocated === checked.paying;

  const submit = () => {
    setTried(true);
    if (!customer || !checked.ok || !checked.paying || dateProblem(paidOn, undefined, today()) || (admin && !store) || !allocOk) return;
    record.mutate(
      {
        customer_id: customer.id,
        store_id: admin ? store : undefined,
        parts: checked.parts,
        installments: checked.installments,
        // Noon Kigali time keeps the chosen calendar day in every time zone the API might format in.
        paid_at: paidOn === today() ? undefined : `${paidOn}T12:00:00+02:00`,
        notes: notes.trim() || null,
        allocations: auto
          ? undefined
          : open.filter((i) => cents(alloc[i.sale_id]) > 0).map((i) => ({ sale_id: i.sale_id, amount: dec(alloc[i.sale_id]) })),
      },
      {
        onSuccess: async ({ payments }) => {
          setUploading(true);
          const uploads = payments.flatMap((p) => proof.map((f) => uploadAttachment('payments', p.id, f).then(() => null, () => p.id)));
          const failed = (await Promise.all(uploads)).find((id) => id !== null);
          await qc.invalidateQueries();
          router.replace(failed ? `/payments/${failed}?upload_failed=1` : payments.length === 1 ? `/payments/${payments[0].id}` : '/payments');
        },
      },
    );
  };

  return (
    <Screen title={t.payments.new} back="/payments">
      <Section>
        <FieldRow min={200}>
          <PickField<Customer>
            label={t.sales.customer}
            display={customer ? customer.company_name || customer.full_name : null}
            path={(q) => `/customers${qs({ q, per_page: 20 })}`}
            title={(c) => (c.company_name ? `${c.company_name} · ${c.full_name}` : c.full_name)}
            subtitle={(c) => (Number(c.debt ?? 0) > 0 ? `${c.phone} · ${fill(t.payments.owes, { amount: money(c.debt) })}` : c.phone)}
            onPick={(c) => {
              setPicked(c);
              setAlloc({});
            }}
            error={tried && !customer ? t.errors.customer_required : null}
          />
          <DateField label={t.payments.paidAt} value={paidOn} onChange={setPaidOn} max={today()} />
          {admin ? <StoreSelect branchesOnly value={store} onChange={setStore} error={tried && !store ? t.common.required : null} /> : null}
        </FieldRow>
        {customer && !statement.data ? <ActivityIndicator color={color.brand} /> : null}
        {owed === 0 ? <Banner tone="success">{t.customers.noDebt}</Banner> : null}
      </Section>

      {owed !== 0 ? (
        <Section title={t.payments.payment}>
          <PaymentParts
            plan={plan}
            onChange={setPlan}
            owed={owed}
            tried={tried}
            requirePayment
            datesNote={open.length > 1 ? t.payments.datesReplaced : undefined}
          />
          {open.length > 1 ? <Check label={t.payments.autoAllocate} value={auto} onChange={setAuto} /> : null}
          {!auto ? (
            <>
              <FieldRow min={220}>
                {open.map((i) => (
                  <NumField
                    key={i.sale_id}
                    label={`${i.number} · ${date(i.posted_at)} · ${fill(t.payments.owes, { amount: money(i.balance) })}`}
                    value={alloc[i.sale_id] ?? ''}
                    onChange={(v) => setAlloc((a) => ({ ...a, [i.sale_id]: v }))}
                    error={alloc[i.sale_id] && !isDecimal(alloc[i.sale_id]) ? t.common.invalidNumber : null}
                  />
                ))}
              </FieldRow>
              <Text style={[type.small, { color: allocOk ? color.muted : color.danger }]}>
                {fill(t.payments.remaining, { amount: money(fromCents(checked.paying - allocated)) })}
              </Text>
            </>
          ) : null}
          <Field label={fill(t.common.optional, { label: t.common.notes })} value={notes} onChangeText={setNotes} multiline />
          <PendingFiles label={fill(t.common.optional, { label: t.payments.proof })} files={proof} onChange={setProof} />
          <ActionError error={record.error} />
          <Button label={t.common.save} busy={record.isPending || uploading} onPress={submit} />
        </Section>
      ) : null}
    </Screen>
  );
}
