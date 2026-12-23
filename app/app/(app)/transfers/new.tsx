import { useRouter } from 'expo-router';
import { useCallback, useEffect, useState } from 'react';
import { Text, View } from 'react-native';

import { useAction, useStoreQty } from '../../../src/api/hooks';
import type { Product, Transfer } from '../../../src/api/types';
import { qty } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { color, type } from '../../../src/theme';
import { ActionError, LineBox, Section } from '../../../src/ui/data';
import { dec, isDecimal, localName, NumField, PickField, productSearch, StoreSelect, useStores } from '../../../src/ui/form';
import { Button, Field, FieldRow, Screen } from '../../../src/ui/kit';

type Line = { product: Product; qty: string };

/** "Store: 25 → 15" for both ends of the transfer; reports how much the source holds. */
function StockPreview({
  line,
  from,
  to,
  onAvailable,
}: {
  line: Line;
  from: string;
  to: string;
  onAvailable: (qty: number | null) => void;
}) {
  const { t } = useI18n();
  const stores = useStores();
  const have = useStoreQty(line.product.id, from);
  const there = useStoreQty(line.product.id, to);
  useEffect(() => onAvailable(have), [have, onAvailable]);
  const moving = isDecimal(line.qty) ? Number(dec(line.qty)) : 0;
  const name = (id: string) => stores.data?.find((s) => s.id === id)?.name ?? '';
  const unit = line.product.unit;
  const row = (store: string, before: number | null, after: number | null) =>
    store && before !== null ? `${name(store)}: ${qty(String(before))} → ${qty(String(after ?? before))} ${unit}` : null;
  const short = have !== null && moving > have;
  return (
    <>
      {[row(from, have, have === null ? null : have - moving), row(to, there, there === null ? null : there + moving)]
        .filter(Boolean)
        .map((text) => (
          <Text key={text} style={[type.small, { color: color.muted }]}>
            {text}
          </Text>
        ))}
      {short ? (
        <Text style={[type.small, { color: color.danger }]}>
          {fill(t.transfers.notEnough, { qty: qty(String(have)), unit, store: name(from) })}
        </Text>
      ) : null}
    </>
  );
}

export default function NewTransferScreen() {
  const { t, lang } = useI18n();
  const router = useRouter();
  const [from, setFrom] = useState('');
  const [to, setTo] = useState('');
  const [notes, setNotes] = useState('');
  const [lines, setLines] = useState<Line[]>([]);
  const [tried, setTried] = useState(false);
  const create = useAction<object, Transfer>('POST', '/transfers', { idempotent: true });
  const [available, setAvailable] = useState<Record<number, number | null>>({});
  const qtyOk = (v: string) => isDecimal(v) && Number(dec(v)) > 0;
  const enough = (l: Line, i: number) => available[i] == null || Number(dec(l.qty)) <= (available[i] as number);
  const reportAvailable = useCallback((i: number, n: number | null) => setAvailable((a) => (a[i] === n ? a : { ...a, [i]: n })), []);

  const submit = () => {
    setTried(true);
    if (!from || !to || from === to || !lines.length || !lines.every((l, i) => qtyOk(l.qty) && enough(l, i))) return;
    create.mutate(
      {
        from_store_id: from,
        to_store_id: to,
        notes: notes.trim() || null,
        items: lines.map((l) => ({ product_id: l.product.id, qty: dec(l.qty) })),
      },
      { onSuccess: (x) => router.replace(`/transfers/${x.id}`) },
    );
  };

  return (
    <Screen title={t.transfers.new} back="/transfers">
      <Section>
        <FieldRow min={220}>
          <StoreSelect label={t.transfers.from} value={from} onChange={setFrom} error={tried && !from ? t.common.required : null} />
          <StoreSelect
            label={t.transfers.to}
            value={to}
            onChange={setTo}
            error={from && from === to ? t.errors.same_store : tried && !to ? t.common.required : null}
          />
        </FieldRow>
        <Field label={fill(t.common.optional, { label: t.common.notes })} value={notes} onChangeText={setNotes} multiline />
      </Section>
      <Section title={t.transfers.items}>
        <Text style={[type.small, { color: color.muted }]}>{t.transfers.fifo}</Text>
        {lines.map((l, i) => (
          <LineBox key={`${l.product.id}-${i}`} title={localName(lang, l.product)} onRemove={() => setLines((ls) => ls.filter((_, j) => j !== i))}>
            <FieldRow min={160}>
              <NumField
                label={`${t.common.qty} (${l.product.unit})`}
                value={l.qty}
                onChange={(v) => setLines((ls) => ls.map((x, j) => (j === i ? { ...x, qty: v } : x)))}
                error={tried && !qtyOk(l.qty) ? t.errors.invalid_quantity : null}
              />
              <View>
                <StockPreview line={l} from={from} to={to === from ? '' : to} onAvailable={(n) => reportAvailable(i, n)} />
              </View>
            </FieldRow>
          </LineBox>
        ))}
        <PickField<Product>
          label={t.transfers.addItem}
          display={null}
          path={(q) => productSearch(q, from || undefined)}
          title={(p) => localName(lang, p)}
          subtitle={(p) => `${qty(p.quantity)} ${p.unit}`}
          exclude={(p) => lines.some((l) => l.product.id === p.id)}
          onPick={(p) => setLines((ls) => [...ls, { product: p, qty: '' }])}
          error={tried && !lines.length ? t.errors.transfer_empty : null}
        />
        <ActionError error={create.error} />
        <Button label={t.common.save} busy={create.isPending} onPress={submit} />
      </Section>
    </Screen>
  );
}
