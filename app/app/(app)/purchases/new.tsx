import { useRouter } from 'expo-router';
import { useState } from 'react';
import { StyleSheet, Text, View } from 'react-native';

import { qs } from '../../../src/api/client';
import { useAction } from '../../../src/api/hooks';
import type { Product, Purchase, Supplier } from '../../../src/api/types';
import { money } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { color, font, space, type } from '../../../src/theme';
import { ActionError, KV, LineBox, Section, Sheet } from '../../../src/ui/data';
import { cents, dateProblem, dec, DateField, fromCents, isDecimal, localName, NumField, PickField, productSearch, today } from '../../../src/ui/form';
import { Button, Field, FieldRow, Screen } from '../../../src/ui/kit';
import { SupplierForm } from '../../../src/ui/SupplierForm';

type Line = { product: Product; qty: string; unit_cost: string; extra_cost: string; new_price: string };

const qtyOk = (l: Line) => isDecimal(l.qty) && Number(dec(l.qty)) > 0;
const extraOk = (l: Line) => !l.extra_cost.trim() || isDecimal(l.extra_cost);
const priceOk = (l: Line) => !l.new_price.trim() || (isDecimal(l.new_price) && cents(l.new_price) > 0);
const lineOk = (l: Line) => qtyOk(l) && isDecimal(l.unit_cost) && extraOk(l) && priceOk(l);

/** Cost of one unit with its extra cost, in cents; null until the unit cost is a number. */
const unitCents = (l: Line) => (isDecimal(l.unit_cost) && extraOk(l) ? cents(l.unit_cost) + cents(l.extra_cost || '0') : null);
const lineCents = (l: Line) => {
  const unit = unitCents(l);
  return unit !== null && qtyOk(l) ? Math.round(Number(dec(l.qty)) * unit) : 0;
};

export default function NewPurchaseScreen() {
  const { t, lang } = useI18n();
  const router = useRouter();
  const [supplier, setSupplier] = useState<Supplier | null>(null);
  const [addingSupplier, setAddingSupplier] = useState(false);
  const [purchaseDate, setPurchaseDate] = useState(today());
  const [notes, setNotes] = useState('');
  const [lines, setLines] = useState<Line[]>([]);
  const [tried, setTried] = useState(false);
  const create = useAction<object, Purchase>('POST', '/purchases', { idempotent: true });

  const setLine = (i: number, patch: Partial<Line>) => setLines((ls) => ls.map((l, j) => (j === i ? { ...l, ...patch } : l)));
  const subtotal = lines.reduce((sum, l) => sum + lineCents(l), 0);

  const submit = () => {
    setTried(true);
    if (!supplier || dateProblem(purchaseDate, undefined, today()) || !lines.length || !lines.every(lineOk)) return;
    create.mutate(
      {
        supplier_id: supplier.id,
        purchase_date: purchaseDate,
        notes: notes.trim() || null,
        items: lines.map((l) => ({
          product_id: l.product.id,
          qty: dec(l.qty),
          unit_cost: dec(l.unit_cost),
          extra_unit_cost: l.extra_cost.trim() ? dec(l.extra_cost) : undefined,
          selling_price: l.new_price.trim() ? dec(l.new_price) : undefined,
        })),
      },
      { onSuccess: (p) => router.replace(`/purchases/${p.id}`) },
    );
  };

  return (
    <Screen title={t.purchases.new} back="/purchases">
      <Section>
        <FieldRow min={240}>
          <View style={{ gap: space.xs }}>
            <PickField<Supplier>
              label={t.purchases.supplier}
              display={supplier?.company_name ?? null}
              path={(q) => `/suppliers${qs({ q, per_page: 20 })}`}
              title={(s) => s.company_name}
              subtitle={(s) => `${s.contact_person} · ${s.phone}`}
              onPick={setSupplier}
              error={tried && !supplier ? t.common.required : null}
            />
            <View style={{ alignSelf: 'flex-start' }}>
              <Button small variant="ghost" label={`+ ${t.suppliers.new}`} onPress={() => setAddingSupplier(true)} />
            </View>
          </View>
          <DateField label={t.purchases.purchaseDate} value={purchaseDate} onChange={setPurchaseDate} max={today()} />
        </FieldRow>
        <Field label={fill(t.common.optional, { label: t.common.notes })} value={notes} onChangeText={setNotes} multiline />
      </Section>

      <Section title={t.purchases.items}>
        <Text style={[type.small, { color: color.muted }]}>{`${t.purchases.receivedInto} ${t.purchases.newPriceHint}`}</Text>
        {lines.map((l, i) => (
          <LineEditor
            key={l.product.id}
            line={l}
            tried={tried}
            onChange={(patch) => setLine(i, patch)}
            onRemove={() => setLines((ls) => ls.filter((_, j) => j !== i))}
          />
        ))}
        <PickField<Product>
          label={t.purchases.addItem}
          display={null}
          path={(q) => productSearch(q)}
          title={(p) => localName(lang, p)}
          subtitle={(p) => `${p.current_price ? money(p.current_price) : t.products.noPrice} · ${p.unit}`}
          exclude={(p) => lines.some((l) => l.product.id === p.id)}
          onPick={(p) => setLines((ls) => [...ls, { product: p, qty: '', unit_cost: '', extra_cost: '', new_price: '' }])}
          error={tried && !lines.length ? t.errors.purchase_empty : null}
        />
        <KV label={t.purchases.subtotal} value={money(fromCents(subtotal))} strong />
        <ActionError error={create.error} />
        <Button label={t.common.save} busy={create.isPending} onPress={submit} />
      </Section>

      <Sheet visible={addingSupplier} title={t.suppliers.new} onClose={() => setAddingSupplier(false)}>
        <SupplierForm
          onSaved={(s) => {
            setSupplier(s);
            setAddingSupplier(false);
          }}
        />
      </Sheet>
    </Screen>
  );
}

function LineEditor({ line: l, tried, onChange, onRemove }: { line: Line; tried: boolean; onChange: (patch: Partial<Line>) => void; onRemove: () => void }) {
  const { t, lang } = useI18n();
  const cost = unitCents(l);
  const current = l.product.current_price ? cents(l.product.current_price) : null;
  const price = l.new_price.trim() ? (priceOk(l) ? cents(l.new_price) : null) : current;
  const profit = cost !== null && price ? price - cost : null;
  const margin = profit !== null && price ? Math.round((profit / price) * 1000) / 10 : null;
  return (
    <LineBox title={localName(lang, l.product)} onRemove={onRemove}>
      <FieldRow min={140}>
        <NumField label={`${t.common.qty} (${l.product.unit})`} value={l.qty} onChange={(v) => onChange({ qty: v })} error={tried && !qtyOk(l) ? t.errors.invalid_quantity : null} />
        <NumField label={t.purchases.unitCost} value={l.unit_cost} onChange={(v) => onChange({ unit_cost: v })} error={tried && !isDecimal(l.unit_cost) ? t.common.invalidNumber : null} />
        <NumField
          label={fill(t.common.optional, { label: t.purchases.extraCost })}
          value={l.extra_cost}
          onChange={(v) => onChange({ extra_cost: v })}
          error={!extraOk(l) ? t.common.invalidNumber : null}
        />
        <NumField
          label={fill(t.common.optional, { label: t.purchases.newPrice })}
          value={l.new_price}
          onChange={(v) => onChange({ new_price: v })}
          error={!priceOk(l) ? t.errors.invalid_price : null}
        />
      </FieldRow>
      <View style={styles.figures}>
        <Figure label={t.purchases.landed} value={cost === null ? '—' : money(fromCents(cost))} />
        <Figure label={t.purchases.sellingPrice} value={current === null ? t.products.noPrice : money(fromCents(current))} />
        <Figure
          label={t.purchases.profitPerUnit}
          value={profit === null ? '—' : fill(t.purchases.margin, { amount: money(fromCents(profit)), percent: String(margin) })}
          tone={profit === null ? undefined : profit < 0 ? color.danger : color.success}
        />
        <Figure label={t.purchases.lineTotal} value={money(fromCents(lineCents(l)))} />
      </View>
      {profit !== null && profit < 0 ? <Text style={[type.small, { color: color.danger }]}>{t.purchases.lossWarning}</Text> : null}
    </LineBox>
  );
}

function Figure({ label, value, tone }: { label: string; value: string; tone?: string }) {
  return (
    <View style={{ flexGrow: 1, flexBasis: 120 }}>
      <Text style={[type.small, { color: color.muted }]}>{label}</Text>
      <Text style={[type.body, { color: tone ?? color.ink, fontFamily: font.semibold, fontVariant: ['tabular-nums'] }]}>{value}</Text>
    </View>
  );
}

const styles = StyleSheet.create({
  figures: { flexDirection: 'row', flexWrap: 'wrap', gap: space.md, paddingTop: space.xs },
});
