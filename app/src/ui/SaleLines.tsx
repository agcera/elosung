import { useCallback, useEffect, useState } from 'react';
import { ActivityIndicator, Text, View } from 'react-native';

import { qs } from '../api/client';
import { useApi, useProductAt } from '../api/hooks';
import type { BatchStock, Page, Product, SaleLine } from '../api/types';
import { date, money, qty as fmtQty } from '../format';
import { fill, useI18n } from '../i18n';
import { color, space, type } from '../theme';
import { Section, Sheet, Toolbar } from './data';
import { dec, isDecimal, localName, NumField, PickField, productSearch } from './form';
import { Banner, Button } from './kit';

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
  /** Explicit batches; absent means the server takes the oldest batches first. */
  batches?: { batch_id: string; batch_no: string; qty: string }[];
};

/** Store quantity per product, reported by the editor and read by `linesValid`. */
export type LineStock = { available: Record<string, number>; report: (productId: string, n: number | null) => void };

export function useLineStock(): LineStock {
  const [available, setAvailable] = useState<Record<string, number>>({});
  const report = useCallback((productId: string, n: number | null) => {
    setAvailable((a) => {
      if (n === null) {
        if (!(productId in a)) return a;
        const { [productId]: _, ...rest } = a;
        return rest;
      }
      return a[productId] === n ? a : { ...a, [productId]: n };
    });
  }, []);
  return { available, report };
}

export const qtyOk = (v: string) => isDecimal(v) && Number(dec(v)) > 0;

export function linesValid(lines: DraftLine[], available: Record<string, number> = {}) {
  return lines.length > 0 && lines.every((l) => qtyOk(l.qty) && (!l.batches || batchSumOk(l))) && enoughStock(lines, available);
}

/** Quantity asked per product across all lines, since the same product may appear twice. */
function asked(lines: DraftLine[]) {
  const m: Record<string, number> = {};
  for (const l of lines) if (qtyOk(l.qty)) m[l.product_id] = (m[l.product_id] ?? 0) + Number(dec(l.qty));
  return m;
}

const enoughStock = (lines: DraftLine[], available: Record<string, number>) =>
  Object.entries(asked(lines)).every(([p, n]) => available[p] === undefined || n <= available[p]);

/** "5 × 1,000 = 5,000" for a line with a price and a valid quantity. */
export function lineCalc(q: string, price: string | null | undefined) {
  if (!price || !qtyOk(q)) return null;
  return `${fmtQty(dec(q))} × ${money(price)} = ${money(String(Number(dec(q)) * Number(price)))}`;
}

/** Today's price (with the quoted one for proforma lines), line total, and store stock before and after. */
function LineInfo({ line, want, storeId, report }: { line: DraftLine; want: number; storeId: string | null; report: LineStock['report'] }) {
  const { t } = useI18n();
  const at = useProductAt(line.product_id, storeId);
  const have = storeId && at ? Number(at.quantity) : null;
  useEffect(() => report(line.product_id, have), [have, line.product_id, report]);
  const price = at ? at.current_price : line.price;
  const quoteDiffers = !!line.quoted_price && !!price && Number(line.quoted_price) !== Number(price);
  const calc = lineCalc(line.qty, price);
  return (
    <>
      {line.quoted_price ? (
        <Text style={[type.small, { color: quoteDiffers ? color.warning : color.muted }]}>
          {fill(quoteDiffers ? t.sales.quotedToday : t.sales.quotedSame, { quoted: money(line.quoted_price), today: price ? money(price) : '—' })}
        </Text>
      ) : price ? (
        <Text style={[type.small, { color: color.muted }]}>{`${t.sales.unitPrice}: ${money(price)}`}</Text>
      ) : null}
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

function batchSumOk(l: DraftLine) {
  if (!l.batches) return true;
  const sum = l.batches.reduce((s, b) => s + (isDecimal(b.qty) ? Number(dec(b.qty)) : NaN), 0);
  return Math.abs(sum - Number(dec(l.qty))) < 1e-9;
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
  return lines.map((l) => ({
    product_id: l.product_id,
    qty: dec(l.qty),
    proforma_item_id: l.proforma_item_id ?? undefined,
    batches: l.batches?.filter((b) => isDecimal(b.qty) && Number(dec(b.qty)) > 0).map((b) => ({ batch_id: b.batch_id, qty: dec(b.qty) })),
  }));
}

/** Editable product lines of a draft sale, with optional batch choice per line. */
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
  const [choosing, setChoosing] = useState<number | null>(null);
  const want = asked(lines);
  const setLine = (i: number, patch: Partial<DraftLine>) => onChange(lines.map((l, j) => (j === i ? { ...l, ...patch } : l)));

  const linked = [...new Set(lines.filter((l) => l.proforma_item_id).map((l) => l.proforma_number ?? ''))];
  const unlink = () => onChange(lines.map((l) => ({ ...l, proforma_item_id: null, proforma_number: null, quoted_price: null })));
  return (
    <Section title={t.sales.items}>
      {linked.length ? (
        <>
          <Banner tone="info">{fill(t.sales.linkedTo, { number: linked.filter(Boolean).join(', ') })}</Banner>
          <Toolbar>
            <Button variant="secondary" label={t.sales.unlink} onPress={unlink} />
          </Toolbar>
        </>
      ) : null}
      {lines.map((l, i) => (
        <Section
          key={`${l.product_id}-${i}`}
          title={localName(lang, l)}
          action={<Button variant="ghost" label={t.common.remove} onPress={() => onChange(lines.filter((_, j) => j !== i))} />}
        >
          <LineInfo line={l} want={want[l.product_id] ?? 0} storeId={storeId} report={stock.report} />
          <NumField
            label={`${t.common.qty} (${l.unit})`}
            value={l.qty}
            onChange={(v) => setLine(i, { qty: v, batches: undefined })}
            error={tried && !qtyOk(l.qty) ? t.errors.invalid_quantity : null}
          />
          <Text style={[type.small, { color: color.muted }]}>
            {l.batches ? l.batches.map((b) => `${b.batch_no}: ${b.qty}`).join(' · ') : t.sales.batchesFifo}
          </Text>
          {!batchSumOk(l) ? <Text style={[type.small, { color: color.danger }]}>{fill(t.sales.batchSum, { qty: l.qty })}</Text> : null}
          <Toolbar>
            <Button variant="secondary" label={t.sales.changeBatches} disabled={!storeId || !qtyOk(l.qty)} onPress={() => setChoosing(i)} />
          </Toolbar>
        </Section>
      ))}
      <PickField<Product>
        label={t.sales.addItem}
        display={null}
        path={(q) => productSearch(q, storeId ?? undefined)}
        title={(p) => localName(lang, p)}
        subtitle={(p) => `${p.sku} · ${p.current_price ? money(p.current_price) : t.products.noPrice} · ${fill(t.products.inStock, { qty: `${fmtQty(p.quantity)} ${p.unit}` })}`}
        exclude={(p) => lines.some((l) => l.product_id === p.id)}
        onPick={(p) =>
          onChange([...lines, { product_id: p.id, name_en: p.name_en, name_rw: p.name_rw, unit: p.unit, price: p.current_price, qty: '1' }])
        }
        error={tried && !lines.length ? t.errors.sale_empty : null}
      />
      {choosing !== null && storeId ? (
        <BatchSheet
          line={lines[choosing]}
          storeId={storeId}
          onClose={() => setChoosing(null)}
          onSave={(batches) => {
            setLine(choosing, { batches });
            setChoosing(null);
          }}
        />
      ) : null}
    </Section>
  );
}

function BatchSheet({
  line,
  storeId,
  onClose,
  onSave,
}: {
  line: DraftLine;
  storeId: string;
  onClose: () => void;
  onSave: (b: DraftLine['batches']) => void;
}) {
  const { t, lang } = useI18n();
  const stock = useApi<Page<BatchStock>>(`/stock/batches${qs({ store_id: storeId, product_id: line.product_id, in_stock_only: true, per_page: 100 })}`);
  const [picks, setPicks] = useState<Record<string, string>>(() =>
    Object.fromEntries((line.batches ?? []).map((b) => [b.batch_id, b.qty])),
  );
  const rows = stock.data?.items ?? [];
  const draft: DraftLine = {
    ...line,
    batches: rows.filter((b) => picks[b.batch_id]).map((b) => ({ batch_id: b.batch_id, batch_no: b.batch_no, qty: picks[b.batch_id] })),
  };
  const over = (b: BatchStock) => isDecimal(picks[b.batch_id] ?? '') && Number(dec(picks[b.batch_id])) > Number(b.quantity);
  const ok = (draft.batches?.length ?? 0) > 0 && batchSumOk(draft) && !rows.some(over);
  return (
    <Sheet visible title={`${t.sales.batches} · ${localName(lang, line)}`} onClose={onClose}>
      <Text style={[type.small, { color: color.muted }]}>{t.sales.batchesHint}</Text>
      <Text style={[type.body, { color: color.text }]}>{fill(t.sales.batchSum, { qty: line.qty })}</Text>
      {stock.isPending ? (
        <ActivityIndicator color={color.brand} />
      ) : (
        rows.map((b) => (
          <View key={b.batch_id} style={{ gap: space.xs }}>
            <NumField
              label={`${b.batch_no} · ${date(b.received_at)} · ${fill(t.sales.available, { qty: fmtQty(b.quantity) })}`}
              value={picks[b.batch_id] ?? ''}
              onChange={(v) => setPicks((p) => ({ ...p, [b.batch_id]: v }))}
              error={
                picks[b.batch_id] && !isDecimal(picks[b.batch_id])
                  ? t.common.invalidNumber
                  : over(b)
                    ? fill(t.sales.batchOver, { qty: fmtQty(b.quantity) })
                    : null
              }
            />
          </View>
        ))
      )}
      <Toolbar>
        <Button label={t.common.save} disabled={!ok} onPress={() => onSave(draft.batches)} />
        <Button variant="secondary" label={t.sales.useOldest} onPress={() => onSave(undefined)} />
      </Toolbar>
    </Sheet>
  );
}
