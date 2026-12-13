import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator, Text } from 'react-native';

import { useQueryClient } from '@tanstack/react-query';

import { qs } from '../../../src/api/client';
import { useAction, useApi } from '../../../src/api/hooks';
import type { Customer, Payment, PaymentMethod, Statement } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { date, money } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { color, type } from '../../../src/theme';
import { ActionError, Check, KV, Section, Segmented } from '../../../src/ui/data';
import { dateProblem, dec, DateField, isDecimal, NumField, PickField, StoreSelect, today } from '../../../src/ui/form';
import { PendingFiles, uploadAttachment, type PickedFile } from '../../../src/ui/Attachments';
import { Banner, Button, Field, Screen } from '../../../src/ui/kit';

const METHODS: PaymentMethod[] = ['CASH', 'MOBILE_MONEY', 'BANK', 'CHEQUE'];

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
  const [amount, setAmount] = useState('');
  const [method, setMethod] = useState<PaymentMethod>('CASH');
  const [reference, setReference] = useState('');
  const [proof, setProof] = useState<PickedFile[]>([]);
  const [uploading, setUploading] = useState(false);
  const qc = useQueryClient();
  const [paidOn, setPaidOn] = useState(today());
  const [notes, setNotes] = useState('');
  const [store, setStore] = useState('');
  const [auto, setAuto] = useState(true);
  const [alloc, setAlloc] = useState<Record<string, string>>({});
  const [tried, setTried] = useState(false);
  const record = useAction<object, Payment>('POST', '/payments', { idempotent: true });

  const amountOk = isDecimal(amount) && Number(dec(amount)) > 0;
  const allocated = Object.values(alloc).reduce((s, v) => s + (isDecimal(v) ? Number(dec(v)) : 0), 0);
  const allocOk = auto || (amountOk && Math.abs(allocated - Number(dec(amount))) < 0.005);
  const debt = statement.data ? Number(statement.data.debt) : null;

  const submit = () => {
    setTried(true);
    if (!customer || !amountOk || dateProblem(paidOn, undefined, today()) || (admin && !store) || !allocOk) return;
    record.mutate(
      {
        customer_id: customer.id,
        store_id: admin ? store : undefined,
        amount: dec(amount),
        method,
        external_ref: reference.trim() || null,
        // Noon Kigali time keeps the chosen calendar day in every time zone the API might format in.
        paid_at: paidOn === today() ? undefined : `${paidOn}T12:00:00+02:00`,
        notes: notes.trim() || null,
        allocations: auto
          ? undefined
          : Object.entries(alloc)
              .filter(([, v]) => isDecimal(v) && Number(dec(v)) > 0)
              .map(([sale_id, v]) => ({ sale_id, amount: dec(v) })),
      },
      {
        onSuccess: async (p) => {
          setUploading(true);
          const failed = (await Promise.allSettled(proof.map((f) => uploadAttachment('payments', p.id, f)))).some((r) => r.status === 'rejected');
          await qc.invalidateQueries();
          router.replace(`/payments/${p.id}${failed ? '?upload_failed=1' : ''}`);
        },
      },
    );
  };

  return (
    <Screen title={t.payments.new} back="/payments">
      <Section>
        <PickField<Customer>
          label={t.sales.customer}
          display={customer ? customer.company_name || customer.full_name : null}
          path={(q) => `/customers${qs({ q, per_page: 20 })}`}
          title={(c) => (c.company_name ? `${c.company_name} · ${c.full_name}` : c.full_name)}
          subtitle={(c) => c.phone}
          onPick={(c) => {
            setPicked(c);
            setAlloc({});
          }}
          error={tried && !customer ? t.errors.customer_required : null}
        />
        {customer ? (
          statement.data ? (
            debt && debt > 0 ? (
              <KV label={t.customers.debt} value={money(statement.data.debt)} strong />
            ) : (
              <Banner tone="success">{t.customers.noDebt}</Banner>
            )
          ) : (
            <ActivityIndicator color={color.brand} />
          )
        ) : null}
      </Section>

      <Section>
        <NumField
          label={t.common.amount}
          value={amount}
          onChange={setAmount}
          error={tried && !amountOk ? t.errors.invalid_amount : amountOk && debt !== null && Number(dec(amount)) > debt ? t.errors.overpayment : null}
        />
        <Segmented label={t.payments.method} value={method} options={METHODS.map((m) => ({ value: m, label: t.methods[m] }))} onChange={setMethod} />
        {method !== 'CASH' ? (
          <Field label={fill(t.common.optional, { label: t.payments.reference })} hint={t.payments.referenceHint} value={reference} onChangeText={setReference} />
        ) : null}
        <PendingFiles label={fill(t.common.optional, { label: t.payments.proof })} files={proof} onChange={setProof} />
        <DateField label={t.payments.paidAt} value={paidOn} onChange={setPaidOn} max={today()} />
        {admin ? (
          <>
            <StoreSelect value={store} onChange={setStore} />
            {tried && !store ? <Text style={[type.small, { color: color.danger }]}>{t.common.required}</Text> : null}
          </>
        ) : null}
      </Section>

      {statement.data?.invoices.length ? (
        <Section title={t.payments.allocation}>
          <Check label={t.payments.autoAllocate} value={auto} onChange={setAuto} />
          {!auto ? (
            <>
              {statement.data.invoices.map((i) => (
                <NumField
                  key={i.sale_id}
                  label={`${i.number} · ${date(i.posted_at)} · ${fill(t.payments.owes, { amount: money(i.balance) })}`}
                  value={alloc[i.sale_id] ?? ''}
                  onChange={(v) => setAlloc((a) => ({ ...a, [i.sale_id]: v }))}
                  error={alloc[i.sale_id] && !isDecimal(alloc[i.sale_id]) ? t.common.invalidNumber : null}
                />
              ))}
              {amountOk ? (
                <Text style={[type.small, { color: allocOk ? color.muted : color.danger }]}>
                  {fill(t.payments.remaining, { amount: money(Number(dec(amount)) - allocated) })}
                </Text>
              ) : null}
            </>
          ) : null}
        </Section>
      ) : null}

      <Section>
        <Field label={fill(t.common.optional, { label: t.common.notes })} value={notes} onChangeText={setNotes} multiline />
        <ActionError error={record.error} />
        <Button label={t.common.save} busy={record.isPending || uploading} onPress={submit} />
      </Section>
    </Screen>
  );
}
