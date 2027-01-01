import { useRouter } from 'expo-router';
import { useState } from 'react';
import { Text } from 'react-native';

import { qs } from '../../../src/api/client';
import { useApi, useList, useSearchTerm } from '../../../src/api/hooks';
import type { Category, Price, Product } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { dateTime, money, moneyShort, qty, qtyShort } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { color, type } from '../../../src/theme';
import { Badge, CellText, Check, FilterBar, KV, Pager, Row, TableList, Toolbar } from '../../../src/ui/data';
import { DetailsSheet } from '../../../src/ui/DetailsSheet';
import { localName, SelectField, StoreSelect } from '../../../src/ui/form';
import { Button, Screen } from '../../../src/ui/kit';
import { ProductPhoto } from '../../../src/ui/ProductImage';
import { useViewing } from '../../../src/ui/useViewing';

export default function ProductsScreen() {
  const { t, lang } = useI18n();
  const user = useUser();
  const router = useRouter();
  const admin = user.role === 'ADMIN';
  const [q, setQ] = useState('');
  const search = useSearchTerm(q);
  const [category, setCategory] = useState('');
  const [store, setStore] = useState('');
  const [low, setLow] = useState(false);
  const [inactive, setInactive] = useState(false);
  const [page, setPage] = useState(1);
  const [viewing, setViewing] = useViewing();
  const categories = useApi<Category[]>('/categories');
  const list = useList<Product>(
    `/products${qs({ q: search, category_id: category, store_id: store, low_stock: low || undefined, include_inactive: inactive || undefined, page, per_page: 25 })}`,
  );
  const reset = <T,>(fn: (v: T) => void) => (v: T) => {
    fn(v);
    setPage(1);
  };
  const categoryName = (p: Product) => {
    const c = categories.data?.find((x) => x.id === p.category_id);
    return c ? localName(lang, c) : '—';
  };
  const badge = (p: Product) => (!p.is_active ? <Badge label={t.common.inactive} /> : p.low_stock ? <Badge label={t.status.LOW} tone="warning" /> : null);

  return (
    <Screen
      title={t.products.title}
      actions={admin ? <Button label={t.products.new} onPress={() => router.push('/products/new')} /> : undefined}
    >
      <FilterBar search={q} onSearch={reset(setQ)} active={[category, store, low, inactive].filter(Boolean).length}>
        {categories.data?.length ? (
          <SelectField
            label={t.products.category}
            value={category}
            options={[{ value: '', label: t.common.all }, ...categories.data.filter((c) => c.is_active).map((c) => ({ value: c.id, label: localName(lang, c) }))]}
            onChange={reset(setCategory)}
          />
        ) : null}
        {admin ? <StoreSelect allowAll value={store} onChange={reset(setStore)} /> : null}
        <Check label={t.products.lowOnly} value={low} onChange={reset(setLow)} />
        {admin ? <Check label={t.common.showInactive} value={inactive} onChange={reset(setInactive)} /> : null}
      </FilterBar>
      <TableList
        query={list}
        items={list.data?.items}
        keyOf={(p) => p.id}
        onPress={(p) => setViewing(p.id)}
        empty={{ icon: 'products', ...t.empty.products }}
        filtered={!!(q || category) || low}
        columns={[
          { key: 'name', label: t.products.name, flex: 2.4, cell: (p) => localName(lang, p) },
          { key: 'category', label: t.products.category, flex: 1.4, cell: categoryName },
          {
            key: 'stock',
            label: t.products.stock,
            right: true,
            cell: (p) => (
              <CellText right tone={p.low_stock ? 'warning' : undefined}>{`${qtyShort(p.quantity)} ${p.unit}`}</CellText>
            ),
          },
          { key: 'price', label: t.products.price, right: true, cell: (p) => (p.current_price ? money(p.current_price) : t.products.noPrice) },
          { key: 'status', label: t.common.status, cell: (p) => badge(p) ?? <Badge label={t.common.active} tone="success" /> },
        ]}
        row={(p) => (
          <Row
            key={p.id}
            title={localName(lang, p)}
            subtitle={categoryName(p)}
            value={p.current_price ? moneyShort(p.current_price) : t.products.noPrice}
            detail={fill(t.products.inStock, { qty: `${qtyShort(p.quantity)} ${p.unit}` })}
            badge={badge(p)}
            onPress={() => setViewing(p.id)}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
      <DetailsSheet<Product> path={viewing && `/products/${viewing}`} title={(p) => (p ? localName(lang, p) : t.products.title)} onClose={() => setViewing(null)}>
        {(p) => (
          <>
            {p.image_key ? <ProductPhoto productId={p.id} imageKey={p.image_key} label={localName(lang, p)} style={{ width: 140 }} /> : null}
            <KV label={t.products.price} value={p.current_price ? money(p.current_price) : t.products.noPrice} strong />
            <KV label={t.products.stock} value={`${qty(p.quantity)} ${p.unit}`} tone={p.low_stock ? 'warning' : undefined} />
            <KV label={t.products.minStock} value={qty(p.min_stock)} />
            <KV label={t.products.category} value={categoryName(p)} />
            <KV label={t.products.nameEn} value={p.name_en} />
            <KV label={t.products.nameRw} value={p.name_rw} />
            {badge(p) ? <KV label={t.common.status} value={badge(p)} /> : null}
            {p.description ? <Text style={[type.body, { color: color.text }]}>{p.description}</Text> : null}
            <PriceHistory productId={p.id} />
            {admin ? (
              <Toolbar>
                <Button
                  label={t.common.edit}
                  onPress={() => {
                    setViewing(null);
                    router.push(`/products/${p.id}`);
                  }}
                />
              </Toolbar>
            ) : null}
          </>
        )}
      </DetailsSheet>
    </Screen>
  );
}

function PriceHistory({ productId }: { productId: string }) {
  const { t } = useI18n();
  const prices = useApi<Price[]>(`/products/${productId}/prices`);
  if (!prices.data?.length) return null;
  return (
    <>
      <Text style={[type.label, { color: color.ink }]}>{t.products.prices}</Text>
      {prices.data.map((pr) => (
        <KV
          key={pr.id}
          label={`${dateTime(pr.valid_from)} → ${pr.valid_to ? dateTime(pr.valid_to) : '…'}`}
          value={money(pr.price)}
          strong={!pr.valid_to}
        />
      ))}
    </>
  );
}
