import { useRouter } from 'expo-router';
import { useState } from 'react';
import { Text } from 'react-native';

import { useAction } from '../../../src/api/hooks';
import type { Product, Transfer } from '../../../src/api/types';
import { fill, useI18n } from '../../../src/i18n';
import { color, type } from '../../../src/theme';
import { ActionError, Section } from '../../../src/ui/data';
import { dec, isDecimal, localName, NumField, PickField, productSearch, StoreSelect } from '../../../src/ui/form';
import { Button, Field, Screen } from '../../../src/ui/kit';

type Line = { product: Product; qty: string };

export default function NewTransferScreen() {
  const { t, lang } = useI18n();
  const router = useRouter();
  const [from, setFrom] = useState('');
  const [to, setTo] = useState('');
  const [notes, setNotes] = useState('');
  const [lines, setLines] = useState<Line[]>([]);
  const [tried, setTried] = useState(false);
  const create = useAction<object, Transfer>('POST', '/transfers', { idempotent: true });
  const qtyOk = (v: string) => isDecimal(v) && Number(dec(v)) > 0;

  const submit = () => {
    setTried(true);
    if (!from || !to || from === to || !lines.length || !lines.every((l) => qtyOk(l.qty))) return;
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
        <StoreSelect label={t.transfers.from} value={from} onChange={setFrom} />
        <StoreSelect label={t.transfers.to} value={to} onChange={setTo} />
        {tried && (!from || !to) ? <Text style={[type.small, { color: color.danger }]}>{t.common.required}</Text> : null}
        {from && from === to ? <Text style={[type.small, { color: color.danger }]}>{t.errors.same_store}</Text> : null}
      </Section>
      <Section title={t.transfers.items}>
        <Text style={[type.small, { color: color.muted }]}>{t.transfers.fifo}</Text>
        {lines.map((l, i) => (
          <Section
            key={`${l.product.id}-${i}`}
            title={localName(lang, l.product)}
            action={<Button variant="ghost" label={t.common.remove} onPress={() => setLines((ls) => ls.filter((_, j) => j !== i))} />}
          >
            <NumField
              label={`${t.common.qty} (${l.product.unit})`}
              value={l.qty}
              onChange={(v) => setLines((ls) => ls.map((x, j) => (j === i ? { ...x, qty: v } : x)))}
              error={tried && !qtyOk(l.qty) ? t.errors.invalid_quantity : null}
            />
          </Section>
        ))}
        <PickField<Product>
          label={t.transfers.addItem}
          display={null}
          path={(q) => productSearch(q, from || undefined)}
          title={(p) => localName(lang, p)}
          subtitle={(p) => `${p.sku} · ${p.quantity} ${p.unit}`}
          onPick={(p) => setLines((ls) => [...ls, { product: p, qty: '' }])}
          error={tried && !lines.length ? t.errors.transfer_empty : null}
        />
      </Section>
      <Section>
        <Field label={fill(t.common.optional, { label: t.common.notes })} value={notes} onChangeText={setNotes} multiline />
        <ActionError error={create.error} />
        <Button label={t.common.save} busy={create.isPending} onPress={submit} />
      </Section>
    </Screen>
  );
}
