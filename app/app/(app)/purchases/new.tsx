import { useRouter } from 'expo-router';
import { useState } from 'react';
import { Text } from 'react-native';

import { qs } from '../../../src/api/client';
import { useAction } from '../../../src/api/hooks';
import type { Product, Purchase, Supplier } from '../../../src/api/types';
import { money, qty } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { color, type } from '../../../src/theme';
import { ActionError, KV, Section, Toolbar } from '../../../src/ui/data';
import { dateProblem, dec, DateField, isDecimal, localName, NumField, PickField, productSearch, today } from '../../../src/ui/form';
import { Button, Field, Screen } from '../../../src/ui/kit';

type Line = { product: Product; qty: string; unit_cost: string; extra_cost: string };

export default function NewPurchaseScreen() {
  const { t, lang } = useI18n();
  const router = useRouter();
  const [supplier, setSupplier] = useState<Supplier | null>(null);
  const [invoiceNo, setInvoiceNo] = useState('');
  const [purchaseDate, setPurchaseDate] = useState(today());
  const [arrivalDate, setArrivalDate] = useState(today());
  const [notes, setNotes] = useState('');
  const [lines, setLines] = useState<Line[]>([]);
  const [tried, setTried] = useState(false);
  const create = useAction<object, Purchase>('POST', '/purchases', { idempotent: true });

  const setLine = (i: number, patch: Partial<Line>) => setLines((ls) => ls.map((l, j) => (j === i ? { ...l, ...patch } : l)));
  const lineOk = (l: Line) => isDecimal(l.qty) && Number(dec(l.qty)) > 0 && isDecimal(l.unit_cost) && (l.extra_cost === '' || isDecimal(l.extra_cost));
  const total = lines.reduce((sum, l) => (lineOk(l) ? sum + Number(dec(l.qty)) * Number(dec(l.unit_cost)) + Number(dec(l.extra_cost || '0')) : sum), 0);

  const submit = () => {
    setTried(true);
    if (!supplier || dateProblem(purchaseDate, undefined, today()) || dateProblem(arrivalDate, purchaseDate) || !lines.length || !lines.every(lineOk)) return;
    create.mutate(
      {
        supplier_id: supplier.id,
        supplier_invoice_no: invoiceNo.trim() || null,
        purchase_date: purchaseDate,
        arrival_date: arrivalDate,
        notes: notes.trim() || null,
        items: lines.map((l) => ({
          product_id: l.product.id,
          qty: dec(l.qty),
          unit_cost: dec(l.unit_cost),
          extra_cost: l.extra_cost ? dec(l.extra_cost) : undefined,
        })),
      },
      { onSuccess: (p) => router.replace(`/purchases/${p.id}`) },
    );
  };

  return (
    <Screen title={t.purchases.new} back="/purchases">
      <Section>
        <PickField<Supplier>
          label={t.purchases.supplier}
          display={supplier?.company_name ?? null}
          path={(q) => `/suppliers${qs({ q, per_page: 20 })}`}
          title={(s) => s.company_name}
          subtitle={(s) => `${s.contact_person} · ${s.phone}`}
          onPick={setSupplier}
          error={tried && !supplier ? t.common.required : null}
        />
        <Field label={fill(t.common.optional, { label: t.purchases.invoiceNo })} value={invoiceNo} onChangeText={setInvoiceNo} />
        <DateField label={t.purchases.purchaseDate} value={purchaseDate} onChange={setPurchaseDate} max={today()} />
        <DateField label={t.purchases.arrivalDate} value={arrivalDate} onChange={setArrivalDate} min={purchaseDate} />
        <Text style={[type.small, { color: color.muted }]}>{t.purchases.receivedInto}</Text>
      </Section>

      <Section title={t.purchases.items}>
        {lines.map((l, i) => (
          <Section key={`${l.product.id}-${i}`} title={localName(lang, l.product)} action={<Button variant="ghost" label={t.common.remove} onPress={() => setLines((ls) => ls.filter((_, j) => j !== i))} />}>
            <NumField label={`${t.common.qty} (${l.product.unit})`} value={l.qty} onChange={(v) => setLine(i, { qty: v })} error={tried && !(isDecimal(l.qty) && Number(dec(l.qty)) > 0) ? t.errors.invalid_quantity : null} />
            <NumField label={t.purchases.unitCost} value={l.unit_cost} onChange={(v) => setLine(i, { unit_cost: v })} error={tried && !isDecimal(l.unit_cost) ? t.common.invalidNumber : null} />
            <NumField
              label={fill(t.common.optional, { label: t.purchases.extraCost })}
              hint={t.purchases.extraCostHint}
              value={l.extra_cost}
              onChange={(v) => setLine(i, { extra_cost: v })}
              error={l.extra_cost && !isDecimal(l.extra_cost) ? t.common.invalidNumber : null}
            />
            {lineOk(l) ? (
              <Text style={[type.label, { color: color.ink }]}>
                {`${qty(dec(l.qty))} × ${money(dec(l.unit_cost))}${l.extra_cost ? ` + ${money(dec(l.extra_cost))}` : ''} = ${money(String(Number(dec(l.qty)) * Number(dec(l.unit_cost)) + Number(dec(l.extra_cost || '0'))))}`}
              </Text>
            ) : null}
          </Section>
        ))}
        <PickField<Product>
          label={t.purchases.addItem}
          display={null}
          path={(q) => productSearch(q)}
          title={(p) => localName(lang, p)}
          subtitle={(p) => `${p.sku} · ${p.unit}`}
          exclude={(p) => lines.some((l) => l.product.id === p.id)}
          onPick={(p) => setLines((ls) => [...ls, { product: p, qty: '', unit_cost: '', extra_cost: '' }])}
          error={tried && !lines.length ? t.errors.purchase_empty : null}
        />
        <KV label={t.purchases.totalCost} value={money(total)} strong />
      </Section>

      <Section>
        <Field label={fill(t.common.optional, { label: t.common.notes })} value={notes} onChangeText={setNotes} multiline />
        <ActionError error={create.error} />
        <Toolbar>
          <Button label={t.common.save} busy={create.isPending} onPress={submit} />
        </Toolbar>
      </Section>
    </Screen>
  );
}
