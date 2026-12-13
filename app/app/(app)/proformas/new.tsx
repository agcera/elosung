import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs } from '../../../src/api/client';
import { useAction } from '../../../src/api/hooks';
import type { Customer, Product, Proforma } from '../../../src/api/types';
import { money, qty } from '../../../src/format';
import { fill, useI18n, type Language } from '../../../src/i18n';
import { blankCustomer, customerBody, CustomerFieldsView, customerValid, type CustomerFields } from '../../../src/ui/CustomerForm';
import { ActionError, KV, Row, Section, Segmented } from '../../../src/ui/data';
import { dec, isDecimal, localName, NumField, PickField, productSearch } from '../../../src/ui/form';
import { Button, Field, Screen } from '../../../src/ui/kit';

type Line = { product: Product; qty: string };

const qtyOk = (v: string) => isDecimal(v) && Number(dec(v)) > 0;

export default function NewProformaScreen() {
  const { t, lang } = useI18n();
  const router = useRouter();
  const [mode, setMode] = useState<'existing' | 'new'>('existing');
  const [customer, setCustomer] = useState<Customer | null>(null);
  const [newCustomer, setNewCustomer] = useState<CustomerFields>(blankCustomer);
  const [language, setLanguage] = useState<Language>(lang);
  const [days, setDays] = useState('');
  const [notes, setNotes] = useState('');
  const [lines, setLines] = useState<Line[]>([]);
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
      },
      { onSuccess: (p) => router.replace(`/proformas/${p.id}`) },
    );
  };

  return (
    <Screen title={t.proformas.new} back="/proformas">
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
          <Section key={l.product.id}>
            <Row
              title={localName(lang, l.product)}
              subtitle={[
                l.product.current_price ? `${money(l.product.current_price)} / ${l.product.unit}` : t.proformas.noPrice,
                fill(t.proformas.available, { qty: `${qty(l.product.quantity)} ${l.product.unit}` }),
              ].join('\n')}
              value={qtyOk(l.qty) && l.product.current_price ? money(String(Number(dec(l.qty)) * Number(l.product.current_price))) : undefined}
            />
            <NumField
              label={`${t.common.qty} (${l.product.unit})`}
              value={l.qty}
              onChange={(v) => setQty(i, v)}
              error={tried && !qtyOk(l.qty) ? t.common.invalidNumber : null}
              hint={qtyOk(l.qty) && Number(dec(l.qty)) > Number(l.product.quantity) ? fill(t.proformas.shortage, { qty: qty(String(Number(dec(l.qty)) - Number(l.product.quantity))) }) : undefined}
            />
            <Button variant="secondary" label={t.common.remove} onPress={() => setLines((ls) => ls.filter((_, j) => j !== i))} />
          </Section>
        ))}
        <PickField<Product>
          label={t.proformas.addProduct}
          display={null}
          path={(q) => productSearch(q)}
          title={(p) => localName(lang, p)}
          subtitle={(p) => [p.sku, p.current_price ? money(p.current_price) : t.proformas.noPrice, `${qty(p.quantity)} ${p.unit}`].join(' · ')}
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
        <Segmented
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
        <Field label={fill(t.common.optional, { label: t.common.notes })} value={notes} onChangeText={setNotes} multiline />
        <ActionError error={create.error} />
        <Button label={t.proformas.issue} busy={create.isPending} onPress={submit} />
      </Section>
    </Screen>
  );
}
