import { useState } from 'react';
import { Text } from 'react-native';

import { qs } from '../../../src/api/client';
import { saveFile } from '../../../src/api/files';
import { useAction, useList, useSearchTerm } from '../../../src/api/hooks';
import type { BatchStock, Movement, StockRow } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { date, dateTime, money, qtyShort } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { color, type } from '../../../src/theme';
import { ActionError, Badge, CellText, Check, FilterBar, Pager, Row, Segmented, Sheet, TableList, Toolbar } from '../../../src/ui/data';
import { dec, isDecimal, localName, NumField, StoreSelect } from '../../../src/ui/form';
import { GroupTabs } from '../../../src/ui/GroupTabs';
import { Button, Field, Screen } from '../../../src/ui/kit';
import { StoreName } from '../../../src/ui/StoreName';

type View = 'product' | 'purchase' | 'movements';

export default function StockScreen() {
  const { t, lang } = useI18n();
  const user = useUser();
  const admin = user.role === 'ADMIN';
  const [view, setView] = useState<View>('product');
  const [store, setStore] = useState('');
  const [inStock, setInStock] = useState(true);
  const [q, setQ] = useState('');
  const search = useSearchTerm(q);
  const [page, setPage] = useState(1);
  const [adjusting, setAdjusting] = useState<BatchStock | null>(null);
  const [fileErr, setFileErr] = useState<unknown>(null);
  const params = { store_id: store, page, per_page: 25 };
  const held = { ...params, q: search, in_stock_only: inStock };
  const products = useList<StockRow>(view === 'product' ? `/stock${qs(held)}` : null);
  const batches = useList<BatchStock>(view === 'purchase' ? `/stock/batches${qs(held)}` : null);
  const movements = useList<Movement>(view === 'movements' ? `/stock/movements${qs(params)}` : null);
  const current = view === 'product' ? products : view === 'purchase' ? batches : movements;
  const change = <T,>(fn: (v: T) => void) => (v: T) => {
    fn(v);
    setPage(1);
  };

  const label = async (b: BatchStock) => {
    setFileErr(null);
    try {
      await saveFile(`/stock/batches/${b.batch_id}/label`, `${b.purchase_number}-${localName(lang, b).replace(/[^\p{L}\p{N}]+/gu, '-')}-label.pdf`);
    } catch (e) {
      setFileErr(e);
    }
  };

  const actions = (b: BatchStock) => (
    <Toolbar>
      <Button small variant="ghost" label={t.stock.label} onPress={() => label(b)} />
      {admin ? <Button small variant="ghost" label={t.stock.adjust} onPress={() => setAdjusting(b)} /> : null}
    </Toolbar>
  );
  const storeName = (x: { store_id: string; store_name: string }) => <StoreName id={x.store_id} name={x.store_name} />;
  const movement = (m: Movement) => t.movements[m.movement_type as keyof typeof t.movements] ?? m.movement_type;
  const signedQty = (m: Movement) => `${Number(m.qty_change) > 0 ? '+' : ''}${qtyShort(m.qty_change)}`;

  return (
    <Screen title={t.stock.title}>
      <GroupTabs route="stock" />
      <Segmented
        value={view}
        options={[
          { value: 'product', label: t.stock.byProduct },
          { value: 'purchase', label: t.stock.byPurchase },
          { value: 'movements', label: t.stock.movements },
        ]}
        onChange={change(setView)}
      />
      {view !== 'movements' ? (
        <FilterBar
          search={q}
          onSearch={change(setQ)}
          hint={view === 'purchase' ? t.stock.searchPurchase : undefined}
          active={Number(!!store) + Number(!inStock)}
        >
          {admin ? <StoreSelect allowAll value={store} onChange={change(setStore)} /> : null}
          <Check label={t.stock.inStockOnly} value={inStock} onChange={change(setInStock)} />
        </FilterBar>
      ) : admin ? (
        <FilterBar>
          <StoreSelect allowAll value={store} onChange={change(setStore)} />
        </FilterBar>
      ) : null}
      <ActionError error={fileErr} />
      {view === 'product' ? (
        <TableList
          query={products}
          items={products.data?.items}
          keyOf={(r) => `${r.store_id}-${r.product_id}`}
          empty={{ icon: 'stock', ...t.empty.stock }}
          filtered={!!(q || store)}
          columns={[
            { key: 'product', label: t.reports.groups.product, flex: 2, cell: (r) => localName(lang, r) },
            { key: 'store', label: t.common.store, flex: 1.5, cell: (r) => <CellText>{storeName(r)}</CellText> },
            { key: 'qty', label: t.common.qty, right: true, cell: (r) => `${qtyShort(r.quantity)} ${r.unit}` },
            { key: 'min', label: t.products.minStock, right: true, cell: (r) => qtyShort(r.min_stock) },
            { key: 'status', label: t.common.status, cell: (r) => (r.low_stock ? <Badge label={t.status.LOW} tone="warning" /> : null) },
          ]}
          row={(r) => (
            <Row
              key={`${r.store_id}-${r.product_id}`}
              title={localName(lang, r)}
              subtitle={storeName(r)}
              value={`${qtyShort(r.quantity)} ${r.unit}`}
              badge={r.low_stock ? <Badge label={t.status.LOW} tone="warning" /> : null}
            />
          )}
        />
      ) : view === 'purchase' ? (
        <TableList
          query={batches}
          items={batches.data?.items}
          keyOf={(b) => `${b.store_id}-${b.batch_id}`}
          empty={{ icon: 'stock', ...t.empty.stock }}
          filtered={!!(q || store)}
          columns={[
            { key: 'purchase', label: t.stock.purchase, flex: 1.4, cell: (b) => b.purchase_number },
            { key: 'product', label: t.reports.groups.product, flex: 1.8, cell: (b) => localName(lang, b) },
            { key: 'store', label: t.common.store, flex: 1.3, cell: (b) => <CellText>{storeName(b)}</CellText> },
            { key: 'received', label: t.stock.received, cell: (b) => date(b.received_at) },
            ...(admin ? [{ key: 'cost', label: t.stock.landed, right: true, cell: (b: BatchStock) => money(b.landed_unit_cost) }] : []),
            { key: 'qty', label: t.common.qty, right: true, flex: 0.8, cell: (b) => qtyShort(b.quantity) },
            { key: 'actions', label: '', right: true, flex: 1.8, cell: actions },
          ]}
          row={(b) => (
            <Row
              key={`${b.store_id}-${b.batch_id}`}
              title={localName(lang, b)}
              subtitle={
                <>
                  {`${b.purchase_number} · `}
                  {storeName(b)}
                  {` · ${t.stock.received} ${date(b.received_at)}${b.landed_unit_cost ? ` · ${t.stock.landed} ${money(b.landed_unit_cost)}` : ''}`}
                </>
              }
              value={qtyShort(b.quantity)}
              badge={actions(b)}
            />
          )}
        />
      ) : (
        <TableList
          query={movements}
          items={movements.data?.items}
          keyOf={(m) => m.id}
          empty={{ icon: 'transfers', ...t.empty.movements }}
          filtered={!!store}
          columns={[
            { key: 'when', label: t.common.date, flex: 1.2, cell: (m) => dateTime(m.created_at) },
            { key: 'type', label: t.stock.movement, flex: 1.2, cell: movement },
            { key: 'product', label: t.reports.groups.product, flex: 1.6, cell: (m) => localName(lang, m) },
            { key: 'store', label: t.common.store, flex: 1.2, cell: (m) => <CellText>{storeName(m)}</CellText> },
            { key: 'ref', label: t.audit.record, flex: 1.3, cell: (m) => m.ref_number ?? m.reason ?? m.purchase_number },
            { key: 'by', label: t.stock.by, flex: 1.2, cell: (m) => m.actor_name },
            { key: 'change', label: t.common.qty, right: true, flex: 0.7, cell: (m) => <CellText right tone={Number(m.qty_change) < 0 ? 'danger' : 'success'}>{signedQty(m)}</CellText> },
            { key: 'balance', label: t.stock.balance, right: true, flex: 0.8, cell: (m) => qtyShort(m.balance_after) },
          ]}
          row={(m) => (
            <Row
              key={m.id}
              title={`${movement(m)} · ${localName(lang, m)}`}
              subtitle={
                <>
                  {`${dateTime(m.created_at)} · `}
                  {storeName(m)}
                  {['', m.purchase_number, m.ref_number === m.purchase_number ? null : m.ref_number, `${t.stock.by} ${m.actor_name}`, m.reason]
                    .filter((x) => x !== null)
                    .join(' · ')}
                </>
              }
              value={signedQty(m)}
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
    <Sheet visible title={`${t.stock.adjust} · ${batch.purchase_number}`} onClose={onClose}>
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
