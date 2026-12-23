import { useCallback, useEffect, useState } from 'react';
import { Text, View } from 'react-native';

import { useProductAt } from '../api/hooks';
import type { Product, SaleLine } from '../api/types';
import { money, qty as fmtQty } from '../format';
import { fill, useI18n } from '../i18n';
import { color, type } from '../theme';
import { KV, LineBox, Section, Toolbar } from './data';
import { cents, dec, fromCents, isDecimal, localName, NumField, PickField, productSearch } from './form';
import { Banner, Button, FieldRow } from './kit';

export type DraftLine = {
  product_id: string;
  name_en: string;
  name_rw: string;
  unit: string;
  price: string | null;
  qty: string;
  proforma_item_id?: string | null;
  proforma_number?: string | null;
  /** Price on the proforma; the sale itself charges today's price. */
  quoted_price?: string | null;
};

type At = { quantity: number | null; price: string | null };

/** Store quantity and today's price per product, reported by the editor and read by the checks below. */
export type LineStock = { at: Record<string, At>; report: (productId: string, at: At | null) => void };

export function useLineStock(): LineStock {
  const [at, setAt] = useState<Record<string, At>>({});
  const report = useCallback((productId: string, next: At | null) => {
    setAt((a) => {
      if (next === null) {
        if (!(productId in a)) return a;
        const { [productId]: _, ...rest } = a;
        return rest;
      }
      const had = a[productId];
      return had && had.quantity === next.quantity && had.price === next.price ? a : { ...a, [productId]: next };
    });
  }, []);
  return { at, report };
}

export const qtyOk = (v: string) => isDecimal(v) && Number(dec(v)) > 0;

export function linesValid(lines: DraftLine[], at: LineStock['at'] = {}) {
  return lines.length > 0 && lines.every((l) => qtyOk(l.qty)) && enoughStock(lines, at);
}

/** Quantity asked per product across all lines, since the same product may appear twice. */
function asked(lines: DraftLine[]) {
  const m: Record<string, number> = {};
  for (const l of lines) if (qtyOk(l.qty)) m[l.product_id] = (m[l.product_id] ?? 0) + Number(dec(l.qty));
  return m;
}

const enoughStock = (lines: DraftLine[], at: LineStock['at']) =>
  Object.entries(asked(lines)).every(([p, n]) => {
    const have = at[p]?.quantity ?? null;
    return have === null || n <= have;
  });

const lineCents = (q: string, price: string) => Math.round(Number(dec(q)) * cents(price));

/** Total at today's prices in cents; null while a line has no valid quantity or no price. */
export function linesCents(lines: DraftLine[], at: LineStock['at'] = {}): number | null {
  if (!lines.length) return null;
  let sum = 0;
  for (const l of lines) {
    const price = at[l.product_id] ? at[l.product_id].price : l.price;
    if (!price || !qtyOk(l.qty)) return null;
    sum += lineCents(l.qty, price);
  }
  return sum;
}

/** "5 × 1,000 = 5,000" for a line with a price and a valid quantity. */
export function lineCalc(q: string, price: string | null | undefined) {
  if (!price || !qtyOk(q)) return null;
  return `${fmtQty(dec(q))} × ${money(price)} = ${money(fromCents(lineCents(q, price)))}`;
}

/** Today's price (with the quoted one for proforma lines), line total, and store stock before and after. */
function LineInfo({ line, want, storeId, report }: { line: DraftLine; want: number; storeId: string | null; report: LineStock['report'] }) {
  const { t } = useI18n();
  const at = useProductAt(line.product_id, storeId);
  const have = storeId && at ? Number(at.quantity) : null;
  const price = at ? at.current_price : line.price;
  const loaded = !!at;
  useEffect(() => report(line.product_id, loaded ? { quantity: have, price } : null), [have, price, loaded, line.product_id, report]);
  const quoteDiffers = !!line.quoted_price && !!price && Number(line.quoted_price) !== Number(price);
  const calc = lineCalc(line.qty, price);
  return (
    <>
      {line.quoted_price ? (
        <Text style={[type.small, { color: quoteDiffers ? color.warning : color.muted }]}>
          {fill(quoteDiffers ? t.sales.quotedToday : t.sales.quotedSame, { quoted: money(line.quoted_price), today: price ? money(price) : '—' })}
        </Text>
      ) : (
        <Text style={[type.small, { color: price ? color.muted : color.danger }]}>{price ? `${t.sales.unitPrice}: ${money(price)}` : t.errors.no_price}</Text>
      )}
      {calc ? <Text style={[type.label, { color: color.ink }]}>{calc}</Text> : null}
      {have === null ? null : want > have ? (
        <Text style={[type.small, { color: color.danger }]}>{fill(t.sales.notEnough, { qty: fmtQty(String(have)), unit: line.unit })}</Text>
      ) : (
        <Text style={[type.small, { color: color.muted }]}>
          {fill(t.sales.stockAfter, { before: fmtQty(String(have)), after: fmtQty(String(have - want)), unit: line.unit })}
        </Text>
      )}
    </>
  );
}

export function fromSaleLine(l: SaleLine): DraftLine {
  return {
    product_id: l.product_id,
    name_en: l.product_name_en,
    name_rw: l.product_name_rw,
    unit: l.unit,
    price: l.unit_price,
    qty: fmtQty(l.qty),
    proforma_item_id: l.proforma_item_id,
    proforma_number: l.proforma_number,
    quoted_price: l.quoted_unit_price,
  };
}

/** Request body items for POST/PUT /sales. */
export function linesBody(lines: DraftLine[]) {
  return lines.map((l) => ({ product_id: l.product_id, qty: dec(l.qty), proforma_item_id: l.proforma_item_id ?? undefined }));
}

/** Editable product lines of a sale, with their subtotal at today's prices. */
export function SaleLinesEditor({
  lines,
  onChange,
  storeId,
  tried,
  stock,
}: {
  lines: DraftLine[];
  onChange: (lines: DraftLine[]) => void;
  storeId: string | null;
  tried: boolean;
  stock: LineStock;
}) {
  const { t, lang } = useI18n();
  const want = asked(lines);
  const setLine = (i: number, patch: Partial<DraftLine>) => onChange(lines.map((l, j) => (j === i ? { ...l, ...patch } : l)));
  const subtotal = linesCents(lines, stock.at);

  const linked = [...new Set(lines.filter((l) => l.proforma_item_id).map((l) => l.proforma_number ?? ''))];
  const unlink = () => onChange(lines.map((l) => ({ ...l, proforma_item_id: null, proforma_number: null, quoted_price: null })));
  return (
    <Section title={t.sales.items}>
      {linked.length ? (
        <>
          <Banner tone="info">{fill(t.sales.linkedTo, { number: linked.filter(Boolean).join(', ') })}</Banner>
          <Toolbar>
            <Button small variant="secondary" label={t.sales.unlink} onPress={unlink} />
          </Toolbar>
        </>
      ) : null}
      {lines.map((l, i) => (
        <LineBox key={`${l.product_id}-${i}`} title={localName(lang, l)} onRemove={() => onChange(lines.filter((_, j) => j !== i))}>
          <FieldRow min={160}>
            <NumField
              label={`${t.common.qty} (${l.unit})`}
              value={l.qty}
              onChange={(v) => setLine(i, { qty: v })}
              error={tried && !qtyOk(l.qty) ? t.errors.invalid_quantity : null}
            />
            <View style={{ gap: 2 }}>
              <LineInfo line={l} want={want[l.product_id] ?? 0} storeId={storeId} report={stock.report} />
            </View>
          </FieldRow>
        </LineBox>
      ))}
      <PickField<Product>
        label={t.sales.addItem}
        display={null}
        path={(q) => productSearch(q, storeId ?? undefined)}
        title={(p) => localName(lang, p)}
        subtitle={(p) => `${p.current_price ? money(p.current_price) : t.products.noPrice} · ${fill(t.products.inStock, { qty: `${fmtQty(p.quantity)} ${p.unit}` })}`}
        exclude={(p) => lines.some((l) => l.product_id === p.id)}
        onPick={(p) =>
          onChange([...lines, { product_id: p.id, name_en: p.name_en, name_rw: p.name_rw, unit: p.unit, price: p.current_price, qty: '1' }])
        }
        error={tried && !lines.length ? t.errors.sale_empty : null}
      />
      {lines.length ? <KV label={t.sales.subtotal} value={subtotal === null ? '—' : money(fromCents(subtotal))} strong /> : null}
    </Section>
  );
}
