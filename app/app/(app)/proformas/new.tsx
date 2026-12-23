import { useQuery } from '@tanstack/react-query';
import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator, Text, View } from 'react-native';

import { api, qs } from '../../../src/api/client';
import { useAction } from '../../../src/api/hooks';
import type { Customer, Page, Product, Proforma, QuoteRequest } from '../../../src/api/types';
import { money, qty } from '../../../src/format';
import { fill, useI18n, type Language } from '../../../src/i18n';
import { blankCustomer, customerBody, CustomerFieldsView, customerValid, type CustomerFields } from '../../../src/ui/CustomerForm';
import { color, type } from '../../../src/theme';
import { ActionError, ErrorRetry, KV, LineBox, Section, Segmented } from '../../../src/ui/data';
import { dec, isDecimal, localName, NumField, PickField, productSearch, SelectField } from '../../../src/ui/form';
import { Banner, Button, Field, FieldRow, Screen } from '../../../src/ui/kit';

type Line = { product: Product; qty: string };

const qtyOk = (v: string) => isDecimal(v) && Number(dec(v)) > 0;

type Initial = { quote: QuoteRequest; customer: Customer | null; lines: Line[] };

/** With `?quote=<id>`: loads the website request, a customer with the same phone, and its products, then opens the form filled in. */
export default function NewProformaScreen() {
  const { quote: quoteId } = useLocalSearchParams<{ quote?: string }>();
  const { t } = useI18n();
  const initial = useQuery({
    queryKey: ['proforma-from-quote', quoteId],
    enabled: !!quoteId,
    queryFn: async (): Promise<Initial> => {
      const quote = await api<QuoteRequest>(`/quote-requests/${quoteId}`);
      const digits = quote.phone.replace(/\D/g, '');
      const found = await api<Page<Customer>>(`/customers${qs({ q: digits.slice(-9), per_page: 5 })}`);
      const customer = found.items.find((c) => c.phone.replace(/\D/g, '').endsWith(digits.slice(-9))) ?? null;
      const products = await Promise.allSettled(quote.items.map((i) => api<Product>(`/products/${i.product_id}`)));
      const lines = products.flatMap((r, i) => (r.status === 'fulfilled' && r.value.current_price ? [{ product: r.value, qty: qty(quote.items[i].qty) }] : []));
      return { quote, customer, lines };
    },
  });
  if (!quoteId) return <ProformaForm />;
  if (!initial.data) {
    return (
      <Screen title={t.proformas.new} back="/quote-requests">
        {initial.isError ? <ErrorRetry error={initial.error} onRetry={() => initial.refetch()} /> : <ActivityIndicator color={color.brand} />}
      </Screen>
    );
  }
  return <ProformaForm initial={initial.data} />;
}

function ProformaForm({ initial }: { initial?: Initial }) {
  const { t, lang } = useI18n();
  const router = useRouter();
  const quote = initial?.quote;
  const [mode, setMode] = useState<'existing' | 'new'>(quote && !initial.customer ? 'new' : 'existing');
  const [customer, setCustomer] = useState<Customer | null>(initial?.customer ?? null);
  const [newCustomer, setNewCustomer] = useState<CustomerFields>(() =>
    quote ? { ...blankCustomer, full_name: quote.name, company_name: quote.company ?? '', phone: quote.phone, email: quote.email ?? '' } : blankCustomer,
  );
  const [language, setLanguage] = useState<Language>(lang);
  const [days, setDays] = useState('');
  const [notes, setNotes] = useState(quote?.message ?? '');
  const [lines, setLines] = useState<Line[]>(initial?.lines ?? []);
  const [tried, setTried] = useState(false);
  const create = useAction<object, Proforma>('POST', '/proformas');

  const daysOk = !days.trim() || (/^\d+$/.test(days.trim()) && Number(days) >= 1 && Number(days) <= 365);
  const setQty = (i: number, v: string) => setLines((ls) => ls.map((l, j) => (j === i ? { ...l, qty: v } : l)));
  const total = lines.reduce((sum, l) => sum + (qtyOk(l.qty) && l.product.current_price ? Number(dec(l.qty)) * Number(l.product.current_price) : 0), 0);

  const submit = () => {
    setTried(true);
    const customerOk = mode === 'existing' ? !!customer : customerValid(newCustomer);
    if (!customerOk || !daysOk || !lines.length || !lines.every((l) => qtyOk(l.qty))) return;
    create.mutate(
      {
        ...(mode === 'existing' ? { customer_id: customer?.id } : { new_customer: customerBody(newCustomer, false) }),
        language,
        valid_days: days.trim() ? Number(days) : undefined,
        notes: notes.trim() || null,
        items: lines.map((l) => ({ product_id: l.product.id, qty: dec(l.qty) })),
        quote_request_id: quote?.id,
      },
      { onSuccess: (p) => router.replace(`/proformas/${p.id}`) },
    );
  };

  return (
    <Screen title={t.proformas.new} back={quote ? '/quote-requests' : '/proformas'}>
      {quote ? <Banner tone="info">{fill(t.proformas.fromQuote, { name: quote.name })}</Banner> : null}
      {quote && initial.customer ? (
        <Banner tone="warning">
          {fill(t.proformas.matchedByPhone, { customer: initial.customer.company_name || initial.customer.full_name, name: quote.name })}
        </Banner>
      ) : null}
      <Section title={t.proformas.customer}>
        <Segmented
          value={mode}
          options={[
            { value: 'existing', label: t.sales.existingCustomer },
            { value: 'new', label: t.sales.newCustomer },
          ]}
          onChange={setMode}
        />
        {mode === 'existing' ? (
          <PickField<Customer>
            label={t.proformas.customer}
            display={customer ? customer.company_name || customer.full_name : null}
            path={(q) => `/customers${qs({ q, per_page: 20 })}`}
            title={(c) => (c.company_name ? `${c.company_name} · ${c.full_name}` : c.full_name)}
            subtitle={(c) => c.phone}
            onPick={setCustomer}
            error={tried && !customer ? t.errors.customer_required : null}
          />
        ) : (
          <CustomerFieldsView value={newCustomer} onChange={setNewCustomer} tried={tried} />
        )}
      </Section>
      <Section title={t.proformas.items}>
        {lines.map((l, i) => (
          <LineBox key={l.product.id} title={localName(lang, l.product)} onRemove={() => setLines((ls) => ls.filter((_, j) => j !== i))}>
            <FieldRow min={160}>
              <NumField
                label={`${t.common.qty} (${l.product.unit})`}
                value={l.qty}
                onChange={(v) => setQty(i, v)}
                error={tried && !qtyOk(l.qty) ? t.common.invalidNumber : null}
                hint={qtyOk(l.qty) && Number(dec(l.qty)) > Number(l.product.quantity) ? fill(t.proformas.shortage, { qty: qty(String(Number(dec(l.qty)) - Number(l.product.quantity))) }) : undefined}
              />
              <View style={{ gap: 2 }}>
                <Text style={[type.small, { color: color.muted }]}>
                  {l.product.current_price ? `${money(l.product.current_price)} / ${l.product.unit}` : t.proformas.noPrice}
                </Text>
                <Text style={[type.small, { color: color.muted }]}>{fill(t.proformas.available, { qty: `${qty(l.product.quantity)} ${l.product.unit}` })}</Text>
                {qtyOk(l.qty) && l.product.current_price ? (
                  <Text style={[type.label, { color: color.ink }]}>{money(String(Number(dec(l.qty)) * Number(l.product.current_price)))}</Text>
                ) : null}
              </View>
            </FieldRow>
          </LineBox>
        ))}
        <PickField<Product>
          label={t.proformas.addProduct}
          display={null}
          path={(q) => productSearch(q)}
          title={(p) => localName(lang, p)}
          subtitle={(p) => [p.current_price ? money(p.current_price) : t.proformas.noPrice, `${qty(p.quantity)} ${p.unit}`].join(' · ')}
          exclude={(p) => lines.some((l) => l.product.id === p.id)}
          onPick={(p) => {
            if (!p.current_price || lines.some((l) => l.product.id === p.id)) return;
            setLines((ls) => [...ls, { product: p, qty: '1' }]);
          }}
          error={tried && !lines.length ? t.errors.proforma_empty : null}
        />
        {lines.length ? <KV label={t.common.total} value={money(String(total))} strong /> : null}
      </Section>
      <Section>
        <FieldRow min={200}>
          <SelectField<Language>
            label={t.proformas.language}
            value={language}
            options={[
              { value: 'en', label: 'English' },
              { value: 'rw', label: 'Kinyarwanda' },
            ]}
            onChange={setLanguage}
          />
          <NumField
            label={fill(t.common.optional, { label: t.proformas.validDays })}
            hint={t.proformas.validDaysHint}
            value={days}
            onChange={setDays}
            error={tried && !daysOk ? t.common.invalidNumber : null}
          />
        </FieldRow>
        <Field label={fill(t.common.optional, { label: t.common.notes })} value={notes} onChangeText={setNotes} multiline />
        <ActionError error={create.error} />
        <Button label={t.proformas.issue} busy={create.isPending} onPress={submit} />
      </Section>
    </Screen>
  );
}
