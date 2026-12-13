import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator, Text } from 'react-native';

import { useAction, useApi } from '../../../src/api/hooks';
import type { Category, Price, Product } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { dateTime, money, qty } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { color, type } from '../../../src/theme';
import { ActionError, Badge, Check, ErrorRetry, KV, Row, Section, Segmented } from '../../../src/ui/data';
import { dec, isDecimal, localName, NumField } from '../../../src/ui/form';
import { Banner, Button, Field, Screen } from '../../../src/ui/kit';
import { ProductImageEditor, ProductPhoto } from '../../../src/ui/ProductImage';

type Form = {
  category_id: string;
  sku: string;
  barcode: string;
  name_en: string;
  name_rw: string;
  description: string;
  brand: string;
  unit: string;
  min_stock: string;
  price: string;
  is_active: boolean;
};

const blank: Form = {
  category_id: '',
  sku: '',
  barcode: '',
  name_en: '',
  name_rw: '',
  description: '',
  brand: '',
  unit: '',
  min_stock: '0',
  price: '',
  is_active: true,
};

export default function ProductScreen() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const isNew = id === 'new';
  const { t, lang } = useI18n();
  const user = useUser();
  const admin = user.role === 'ADMIN';
  const product = useApi<Product>(isNew ? null : `/products/${id}`);
  const p = product.data;

  if (!isNew && !p) {
    return (
      <Screen title={t.products.title} back="/products">
        {product.isError ? <ErrorRetry error={product.error} onRetry={() => product.refetch()} /> : <ActivityIndicator color={color.brand} />}
      </Screen>
    );
  }

  return (
    <Screen title={p ? localName(lang, p) : t.products.new} back="/products">
      {p ? (
        <Section>
          {admin ? (
            <ProductImageEditor productId={p.id} imageKey={p.image_key} label={localName(lang, p)} />
          ) : p.image_key ? (
            <ProductPhoto productId={p.id} imageKey={p.image_key} label={localName(lang, p)} style={{ width: 160 }} />
          ) : null}
          <KV label={t.products.price} value={p.current_price ? money(p.current_price) : t.products.noPrice} strong />
          <KV label={t.common.qty} value={`${qty(p.quantity)} ${p.unit}`} />
          {p.low_stock ? <Badge label={t.status.LOW} tone="warning" /> : null}
        </Section>
      ) : null}
      {admin ? <ProductForm key={p?.id ?? 'new'} product={p} /> : p ? <ProductView product={p} /> : null}
      {p ? <Prices product={p} admin={admin} /> : null}
    </Screen>
  );
}

function ProductView({ product: p }: { product: Product }) {
  const { t } = useI18n();
  return (
    <Section>
      <KV label={t.products.sku} value={p.sku} />
      {p.barcode ? <KV label={t.products.barcode} value={p.barcode} /> : null}
      <KV label={t.products.nameEn} value={p.name_en} />
      <KV label={t.products.nameRw} value={p.name_rw} />
      {p.brand ? <KV label={t.products.brand} value={p.brand} /> : null}
      <KV label={t.products.unit} value={p.unit} />
      <KV label={t.products.minStock} value={qty(p.min_stock)} />
      {p.description ? <Text style={[type.body, { color: color.text }]}>{p.description}</Text> : null}
    </Section>
  );
}

function ProductForm({ product }: { product?: Product }) {
  const { t, lang } = useI18n();
  const router = useRouter();
  const categories = useApi<Category[]>('/categories');
  const [f, setF] = useState<Form>(() =>
    product
      ? {
        category_id: product.category_id,
        sku: product.sku,
        barcode: product.barcode ?? '',
        name_en: product.name_en,
        name_rw: product.name_rw,
        description: product.description ?? '',
        brand: product.brand ?? '',
        unit: product.unit,
        min_stock: qty(product.min_stock),
        price: '',
        is_active: product.is_active,
      }
      : blank,
  );
  const [tried, setTried] = useState(false);
  const [saved, setSaved] = useState(false);
  const create = useAction<object, Product>('POST', '/products');
  const update = useAction<object, Product>('PATCH', `/products/${product?.id}`);
  const action = product ? update : create;


  const set = <K extends keyof Form>(k: K) => (v: Form[K]) => {
    setSaved(false);
    setF((x) => ({ ...x, [k]: v }));
  };
  const req = (v: string) => (tried && !v.trim() ? t.common.required : null);
  const priceBad = !product && f.price.trim() !== '' && !isDecimal(f.price);
  const minBad = !isDecimal(f.min_stock);

  const submit = () => {
    setTried(true);
    if (!f.category_id || !f.sku.trim() || !f.name_en.trim() || !f.name_rw.trim() || !f.unit.trim() || priceBad || minBad) return;
    const body = {
      category_id: f.category_id,
      sku: f.sku.trim(),
      barcode: f.barcode.trim() || null,
      name_en: f.name_en.trim(),
      name_rw: f.name_rw.trim(),
      description: f.description.trim() || null,
      brand: f.brand.trim() || null,
      unit: f.unit.trim(),
      min_stock: dec(f.min_stock),
      ...(product ? { is_active: f.is_active } : { price: f.price.trim() ? dec(f.price) : undefined }),
    };
    action.mutate(body, {
      onSuccess: (p) => {
        if (product) setSaved(true);
        else router.replace(`/products/${p.id}`);
      },
    });
  };

  return (
    <Section>
      {categories.isPending ? (
        <ActivityIndicator color={color.brand} />
      ) : (
        <Segmented
          label={t.products.category}
          value={f.category_id}
          options={(categories.data ?? []).filter((c) => c.is_active || c.id === f.category_id).map((c) => ({ value: c.id, label: localName(lang, c) }))}
          onChange={set('category_id')}
        />
      )}
      {tried && !f.category_id ? <Text style={[type.small, { color: color.danger }]}>{t.common.required}</Text> : null}
      <Field label={t.products.sku} value={f.sku} onChangeText={set('sku')} autoCapitalize="characters" error={req(f.sku)} />
      <Field label={fill(t.common.optional, { label: t.products.barcode })} value={f.barcode} onChangeText={set('barcode')} />
      <Field label={t.products.nameEn} value={f.name_en} onChangeText={set('name_en')} error={req(f.name_en)} />
      <Field label={t.products.nameRw} value={f.name_rw} onChangeText={set('name_rw')} error={req(f.name_rw)} />
      <Field label={fill(t.common.optional, { label: t.products.brand })} value={f.brand} onChangeText={set('brand')} />
      <Field label={t.products.unit} hint={t.products.unitHint} value={f.unit} onChangeText={set('unit')} error={req(f.unit)} />
      <NumField label={t.products.minStock} value={f.min_stock} onChange={set('min_stock')} error={minBad ? t.common.invalidNumber : null} />
      {!product ? (
        <NumField
          label={fill(t.common.optional, { label: t.products.price })}
          value={f.price}
          onChange={set('price')}
          error={priceBad ? t.common.invalidNumber : null}
        />
      ) : null}
      <Field
        label={fill(t.common.optional, { label: t.products.description })}
        value={f.description}
        onChangeText={set('description')}
        multiline
      />
      {product ? <Check label={t.common.active} value={f.is_active} onChange={set('is_active')} /> : null}
      <ActionError error={action.error} />
      {saved ? <Banner tone="success">{t.common.saved}</Banner> : null}
      <Button label={product ? t.common.save : t.common.create} busy={action.isPending} onPress={submit} />
    </Section>
  );
}

function Prices({ product, admin }: { product: Product; admin: boolean }) {
  const { t } = useI18n();
  const prices = useApi<Price[]>(`/products/${product.id}/prices`);
  const [price, setPrice] = useState('');
  const setNew = useAction<{ price: string }>('POST', `/products/${product.id}/prices`);
  const bad = price.trim() !== '' && !isDecimal(price);
  return (
    <Section title={t.products.prices}>
      {admin ? (
        <>
          <NumField label={t.products.setPrice} value={price} onChange={setPrice} error={bad ? t.common.invalidNumber : null} />
          <ActionError error={setNew.error} />
          <Button
            variant="secondary"
            label={t.common.save}
            busy={setNew.isPending}
            disabled={!price.trim() || bad}
            onPress={() => setNew.mutate({ price: dec(price) }, { onSuccess: () => setPrice('') })}
          />
        </>
      ) : null}
      {(prices.data ?? []).map((pr) => (
        <Row
          key={pr.id}
          title={money(pr.price)}
          subtitle={`${dateTime(pr.valid_from)} → ${pr.valid_to ? dateTime(pr.valid_to) : '…'}`}
          badge={!pr.valid_to ? <Badge label={t.products.current} tone="success" /> : null}
        />
      ))}
    </Section>
  );
}
