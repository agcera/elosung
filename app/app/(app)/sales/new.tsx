import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator, Text } from 'react-native';

import { useQueryClient } from '@tanstack/react-query';
import { randomUUID } from 'expo-crypto';

import { api, ApiError, qs } from '../../../src/api/client';
import { useAction, useApi } from '../../../src/api/hooks';
import type { Customer, Proforma, Sale } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { fill, useI18n } from '../../../src/i18n';
import { color, type } from '../../../src/theme';
import { blankCustomer, customerBody, CustomerFieldsView, customerValid, type CustomerFields } from '../../../src/ui/CustomerForm';
import { ActionError, Check, ErrorRetry, Section, Segmented, Toolbar } from '../../../src/ui/data';
import { PickField, StoreSelect } from '../../../src/ui/form';
import { Button, Field, FieldRow, Screen } from '../../../src/ui/kit';
import { checkPlan, PaymentParts, usePaymentPlan } from '../../../src/ui/PaymentParts';
import { linesBody, linesCents, linesValid, SaleLinesEditor, useLineStock, type DraftLine } from '../../../src/ui/SaleLines';

export default function NewSaleScreen() {
  const { customer: customerParam, proforma: proformaParam } = useLocalSearchParams<{ customer?: string; proforma?: string }>();
  const { t } = useI18n();
  const proforma = useApi<Proforma>(proformaParam ? `/proformas/${proformaParam}` : null);
  const customerId = customerParam ?? proforma.data?.customer_id;
  const preset = useApi<Customer>(customerId ? `/customers/${customerId}` : null);
  const loading = (proformaParam && !proforma.data) || (customerId && !preset.data);
  if (loading) {
    const failed = proforma.isError ? proforma : preset.isError ? preset : null;
    return (
      <Screen title={t.sales.new} back="/sales">
        {failed ? <ErrorRetry error={failed.error} onRetry={() => failed.refetch()} /> : <ActivityIndicator color={color.brand} />}
      </Screen>
    );
  }
  return <NewSaleForm customer={preset.data ?? null} proforma={proforma.data ?? null} />;
}

/** Lines still open on a proforma, as sale lines that convert them. */
function proformaLines(p: Proforma): DraftLine[] {
  return p.lines
    .filter((l) => Number(l.remaining_qty) > 0)
    .map((l) => ({
      product_id: l.product_id,
      name_en: l.product_name_en,
      name_rw: l.product_name_rw,
      unit: l.unit,
      price: l.unit_price,
      qty: l.remaining_qty,
      proforma_item_id: l.id,
      proforma_number: p.number,
      quoted_price: l.unit_price,
    }));
}

function NewSaleForm({ customer: presetCustomer, proforma }: { customer: Customer | null; proforma: Proforma | null }) {
  const { t } = useI18n();
  const user = useUser();
  const router = useRouter();
  const admin = user.role === 'ADMIN';
  const [mode, setMode] = useState<'existing' | 'new'>('existing');
  const [picked, setPicked] = useState<Customer | null>(null);
  const [newCustomer, setNewCustomer] = useState<CustomerFields>(blankCustomer);
  const [store, setStore] = useState('');
  const [notes, setNotes] = useState('');
  const [lines, setLines] = useState<DraftLine[]>(() => (proforma ? proformaLines(proforma) : []));
  const stock = useLineStock();
  const [plan, setPlan] = usePaymentPlan();
  const [tried, setTried] = useState(false);
  /** The payment was checked too, which saving a draft does not need. */
  const [triedPay, setTriedPay] = useState(false);
  const [acceptQuote, setAcceptQuote] = useState(false);
  const [posting, setPosting] = useState(false);
  const linked = lines.some((l) => l.proforma_item_id);
  const create = useAction<object, Sale>('POST', '/sales');
  const qc = useQueryClient();
  const customer = picked ?? presetCustomer;
  const storeId = admin ? store || null : user.store_id;
  const owed = linesCents(lines, stock.at);

  const submit = (postNow: boolean) => {
    setTried(true);
    if (postNow) setTriedPay(true);
    const checked = checkPlan(plan, owed);
    const customerOk = mode === 'existing' ? !!customer : customerValid(newCustomer);
    if (!customerOk || !storeId || !linesValid(lines, stock.at) || (postNow && !checked.ok)) return;
    create.mutate(
      {
        ...(mode === 'existing' ? { customer_id: customer?.id } : { new_customer: customerBody(newCustomer, false) }),
        store_id: admin ? storeId : undefined,
        notes: notes.trim() || (proforma && linked ? fill(t.sales.fromProforma, { number: proforma.number }) : null),
        items: linesBody(lines),
      },
      {
        onSuccess: async (s) => {
          if (!postNow) return router.replace(`/sales/${s.id}`);
          setPosting(true);
          let failed = '';
          try {
            await api(`/sales/${s.id}/post`, {
              method: 'POST',
              headers: { 'Idempotency-Key': randomUUID() },
              json: { accept_quote_price_changes: acceptQuote, payments: checked.parts, installments: checked.installments },
            });
          } catch (e) {
            failed = `?post_failed=${e instanceof ApiError ? e.code : 'network'}`;
          }
          await qc.invalidateQueries();
          router.replace(`/sales/${s.id}${failed}`);
        },
      },
    );
  };

  return (
    <Screen title={t.sales.new} back="/sales">
      <Section>
        <Segmented
          value={mode}
          options={[
            { value: 'existing', label: t.sales.existingCustomer },
            { value: 'new', label: t.sales.newCustomer },
          ]}
          onChange={setMode}
        />
        {mode === 'new' ? <CustomerFieldsView value={newCustomer} onChange={setNewCustomer} tried={tried} /> : null}
        <FieldRow min={220}>
          {mode === 'existing' ? (
            <PickField<Customer>
              label={t.sales.customer}
              display={customer ? customer.company_name || customer.full_name : null}
              path={(q) => `/customers${qs({ q, per_page: 20 })}`}
              title={(c) => (c.company_name ? `${c.company_name} · ${c.full_name}` : c.full_name)}
              subtitle={(c) => c.phone}
              onPick={setPicked}
              error={tried && !customer ? t.errors.customer_required : null}
            />
          ) : null}
          {admin ? <StoreSelect branchesOnly value={store} onChange={setStore} error={tried && !store ? t.common.required : null} /> : null}
        </FieldRow>
        <Field label={fill(t.common.optional, { label: t.common.notes })} value={notes} onChangeText={setNotes} multiline />
      </Section>
      <SaleLinesEditor lines={lines} onChange={setLines} storeId={storeId} tried={tried} stock={stock} />
      <Section title={t.payments.payment}>
        {owed === null ? (
          <Text style={[type.small, { color: color.muted }]}>{t.sales.notPriced}</Text>
        ) : (
          <PaymentParts plan={plan} onChange={setPlan} owed={owed} tried={triedPay} />
        )}
        {linked ? <Check label={t.sales.acceptQuote} value={acceptQuote} onChange={setAcceptQuote} /> : null}
        <ActionError error={create.error} />
        <Toolbar>
          <Button label={t.sales.createAndPost} busy={create.isPending || posting} onPress={() => submit(true)} />
          <Button variant="secondary" label={t.sales.saveDraft} busy={create.isPending && !posting} onPress={() => submit(false)} />
        </Toolbar>
      </Section>
    </Screen>
  );
}
