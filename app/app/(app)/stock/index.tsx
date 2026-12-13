import { useState } from 'react';
import { Text } from 'react-native';

import { qs } from '../../../src/api/client';
import { saveFile } from '../../../src/api/files';
import { useAction, useList } from '../../../src/api/hooks';
import type { BatchStock, Movement, StockRow } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { date, dateTime, money, qtyShort } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { color, type } from '../../../src/theme';
import { ActionError, Badge, Check, ListBody, Pager, Row, Segmented, Sheet, Toolbar } from '../../../src/ui/data';
import { dec, isDecimal, localName, NumField, StoreSelect } from '../../../src/ui/form';
import { Button, Field, Screen } from '../../../src/ui/kit';

type View = 'product' | 'batch' | 'movements';

export default function StockScreen() {
  const { t, lang } = useI18n();
  const user = useUser();
  const admin = user.role === 'ADMIN';
  const [view, setView] = useState<View>('product');
  const [store, setStore] = useState('');
  const [inStock, setInStock] = useState(true);
  const [page, setPage] = useState(1);
  const [adjusting, setAdjusting] = useState<BatchStock | null>(null);
  const [fileErr, setFileErr] = useState<unknown>(null);
  const params = { store_id: store, in_stock_only: view === 'movements' ? undefined : inStock, page, per_page: 25 };
  const products = useList<StockRow>(view === 'product' ? `/stock${qs(params)}` : null);
  const batches = useList<BatchStock>(view === 'batch' ? `/stock/batches${qs(params)}` : null);
  const movements = useList<Movement>(view === 'movements' ? `/stock/movements${qs(params)}` : null);
  const current = view === 'product' ? products : view === 'batch' ? batches : movements;
  const change = <T,>(fn: (v: T) => void) => (v: T) => {
    fn(v);
    setPage(1);
  };

  const label = async (b: BatchStock) => {
    setFileErr(null);
    try {
      await saveFile(`/stock/batches/${b.batch_id}/label`, `${b.batch_no}.pdf`);
    } catch (e) {
      setFileErr(e);
    }
  };

  return (
    <Screen title={t.stock.title}>
      <Segmented
        value={view}
        options={[
          { value: 'product', label: t.stock.byProduct },
          { value: 'batch', label: t.stock.byBatch },
          { value: 'movements', label: t.stock.movements },
        ]}
        onChange={change(setView)}
      />
      {admin ? <StoreSelect allowAll value={store} onChange={change(setStore)} /> : null}
      {view !== 'movements' ? <Check label={t.stock.inStockOnly} value={inStock} onChange={change(setInStock)} /> : null}
      <ActionError error={fileErr} />
      {view === 'product' ? (
        <ListBody
          query={products}
          items={products.data?.items}
          render={(r) => (
            <Row
              key={`${r.store_id}-${r.product_id}`}
              title={localName(lang, r)}
              subtitle={`${r.sku} · ${r.store_name}`}
              value={`${qtyShort(r.quantity)} ${r.unit}`}
              badge={r.low_stock ? <Badge label={t.status.LOW} tone="warning" /> : null}
            />
          )}
        />
      ) : view === 'batch' ? (
        <ListBody
          query={batches}
          items={batches.data?.items}
          render={(b) => (
            <Row
              key={`${b.store_id}-${b.batch_id}`}
              title={`${b.batch_no} · ${localName(lang, b)}`}
              subtitle={`${b.store_name} · ${t.stock.received} ${date(b.received_at)}${b.landed_unit_cost ? ` · ${t.stock.landed} ${money(b.landed_unit_cost)}` : ''}`}
              value={qtyShort(b.quantity)}
              badge={
                <Toolbar>
                  <Button variant="ghost" label={t.stock.label} onPress={() => label(b)} />
                  {admin ? <Button variant="ghost" label={t.stock.adjust} onPress={() => setAdjusting(b)} /> : null}
                </Toolbar>
              }
            />
          )}
        />
      ) : (
        <ListBody
          query={movements}
          items={movements.data?.items}
          render={(m) => (
            <Row
              key={m.id}
              title={`${t.movements[m.movement_type as keyof typeof t.movements] ?? m.movement_type} · ${localName(lang, m)}`}
              subtitle={[dateTime(m.created_at), m.store_name, m.batch_no, m.ref_number, `${t.stock.by} ${m.actor_name}`, m.reason].filter(Boolean).join(' · ')}
              value={`${Number(m.qty_change) > 0 ? '+' : ''}${qtyShort(m.qty_change)}`}
              detail={`${t.stock.balance} ${qtyShort(m.balance_after)}`}
            />
          )}
        />
      )}
      {current.data ? <Pager page={page} perPage={current.data.per_page} total={current.data.total} onPage={setPage} /> : null}
      {adjusting ? <AdjustSheet batch={adjusting} onClose={() => setAdjusting(null)} /> : null}
    </Screen>
  );
}

function AdjustSheet({ batch, onClose }: { batch: BatchStock; onClose: () => void }) {
  const { t, lang } = useI18n();
  const [change, setChange] = useState('');
  const [reason, setReason] = useState('');
  const adjust = useAction<object>('POST', '/stock/adjustments');
  const bad = change !== '' && (!isDecimal(change, true) || Number(dec(change)) === 0);
  const after = !bad && change !== '' ? Number(batch.quantity) + Number(dec(change)) : null;
  const below = after !== null && after < 0;
  return (
    <Sheet visible title={`${t.stock.adjust} · ${batch.batch_no}`} onClose={onClose}>
      <Row title={localName(lang, batch)} subtitle={batch.store_name} value={qtyShort(batch.quantity)} />
      <NumField allowNegative label={t.stock.qtyChange} hint={t.stock.adjustIntro} value={change} onChange={setChange} error={bad ? t.errors.invalid_quantity : below ? fill(t.stock.adjustBelow, { qty: qtyShort(batch.quantity) }) : null} />
      {after !== null && !below ? (
        <Text style={[type.small, { color: color.muted }]}>{fill(t.stock.adjustAfter, { before: qtyShort(batch.quantity), after: qtyShort(String(after)) })}</Text>
      ) : null}
      <Field label={t.common.reason} hint={t.common.reasonHint} value={reason} onChangeText={setReason} multiline />
      <ActionError error={adjust.error} />
      <Button
        label={t.common.save}
        busy={adjust.isPending}
        disabled={!change || bad || below || !reason.trim()}
        onPress={() =>
          adjust.mutate(
            { store_id: batch.store_id, batch_id: batch.batch_id, qty_change: dec(change), reason: reason.trim() },
            { onSuccess: onClose },
          )
        }
      />
    </Sheet>
  );
}
