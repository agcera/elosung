import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs } from '../../../src/api/client';
import { useApi, useList, useSearchTerm } from '../../../src/api/hooks';
import type { Category, Product } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { moneyShort, qtyShort } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { Badge, Check, ListBody, Pager, Row, Toolbar } from '../../../src/ui/data';
import { localName, SelectField, StoreSelect } from '../../../src/ui/form';
import { Button, Field, Screen } from '../../../src/ui/kit';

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
  const categories = useApi<Category[]>('/categories');
  const list = useList<Product>(
    `/products${qs({ q: search, category_id: category, store_id: store, low_stock: low || undefined, include_inactive: inactive || undefined, page, per_page: 25 })}`,
  );
  const reset = <T,>(fn: (v: T) => void) => (v: T) => {
    fn(v);
    setPage(1);
  };

  return (
    <Screen
      title={t.products.title}
      actions={admin ? <Button label={t.products.new} onPress={() => router.push('/products/new')} /> : undefined}
    >
      <Field label={t.common.search} value={q} onChangeText={reset(setQ)} autoCorrect={false} />
      {categories.data?.length ? (
        <SelectField
          label={t.products.category}
          value={category}
          options={[{ value: '', label: t.common.all }, ...categories.data.filter((c) => c.is_active).map((c) => ({ value: c.id, label: localName(lang, c) }))]}
          onChange={reset(setCategory)}
        />
      ) : null}
      {admin ? <StoreSelect allowAll value={store} onChange={reset(setStore)} /> : null}
      <Toolbar>
        <Check label={t.products.lowOnly} value={low} onChange={reset(setLow)} />
        {admin ? <Check label={t.common.showInactive} value={inactive} onChange={reset(setInactive)} /> : null}
      </Toolbar>
      <ListBody
        query={list}
        items={list.data?.items}
        empty={q || category || low ? t.common.noMatch : t.common.empty}
        render={(p) => (
          <Row
            key={p.id}
            title={localName(lang, p)}
            subtitle={[p.sku, p.brand].filter(Boolean).join(' · ')}
            value={p.current_price ? moneyShort(p.current_price) : t.products.noPrice}
            detail={fill(t.products.inStock, { qty: `${qtyShort(p.quantity)} ${p.unit}` })}
            badge={!p.is_active ? <Badge label={t.common.inactive} /> : p.low_stock ? <Badge label={t.status.LOW} tone="warning" /> : null}
            onPress={() => router.push(`/products/${p.id}`)}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
    </Screen>
  );
}
