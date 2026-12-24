import { useQueryClient } from '@tanstack/react-query';
import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator, View } from 'react-native';

import { useAction, useApi } from '../../../src/api/hooks';
import type { Category, Product } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { money, qty } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { color, space } from '../../../src/theme';
import { ActionError, Check, ErrorRetry, KV, Section } from '../../../src/ui/data';
import { dec, isDecimal, localName, NumField, SelectField } from '../../../src/ui/form';
import { Banner, Button, Field, FieldRow, Screen } from '../../../src/ui/kit';
import { PendingProductImage, ProductImageEditor, uploadProductImage, type PickedImage } from '../../../src/ui/ProductImage';

type Form = {
  category_id: string;
  name_en: string;
  name_rw: string;
  description: string;
  unit: string;
  min_stock: string;
  price: string;
  is_active: boolean;
};

const blank: Form = {
  category_id: '',
  name_en: '',
  name_rw: '',
  description: '',
  unit: '',
  min_stock: '0',
  price: '',
  is_active: true,
};

const priceOk = (s: string) => isDecimal(s) && Number(dec(s)) > 0;

/** Create or edit form; the details are read in the dialog on the list. */
export default function ProductScreen() {
  const { id, image } = useLocalSearchParams<{ id: string; image?: string }>();
  const isNew = id === 'new';
  const { t, lang } = useI18n();
  const user = useUser();
  const product = useApi<Product>(isNew ? null : `/products/${id}`);
  const p = product.data;

  if (user.role !== 'ADMIN') {
    return (
      <Screen title={t.products.title} back="/products">
        <Banner tone="danger">{t.errors.forbidden}</Banner>
      </Screen>
    );
  }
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
          {image === 'failed' && !p.image_key ? <Banner tone="danger">{t.products.imageNotSaved}</Banner> : null}
          <FieldRow min={280}>
            <ProductImageEditor productId={p.id} imageKey={p.image_key} label={localName(lang, p)} />
            <SetPrice product={p} />
          </FieldRow>
        </Section>
      ) : null}
      <ProductForm key={p?.id ?? 'new'} product={p} />
    </Screen>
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
          name_en: product.name_en,
          name_rw: product.name_rw,
          description: product.description ?? '',
          unit: product.unit,
          min_stock: qty(product.min_stock),
          price: '',
          is_active: product.is_active,
        }
      : blank,
  );
  const [tried, setTried] = useState(false);
  const [image, setImage] = useState<PickedImage | null>(null);
  const [uploading, setUploading] = useState(false);
  const qc = useQueryClient();
  const create = useAction<object, Product>('POST', '/products');
  const update = useAction<object, Product>('PATCH', `/products/${product?.id}`);
  const action = product ? update : create;

  const set = <K extends keyof Form>(k: K) => (v: Form[K]) => setF((x) => ({ ...x, [k]: v }));
  const req = (v: string) => (tried && !v.trim() ? t.common.required : null);
  const priceBad = !product && !priceOk(f.price);
  const minBad = !isDecimal(f.min_stock);

  const finish = async (p: Product) => {
    if (image) {
      setUploading(true);
      try {
        await uploadProductImage(p.id, image);
        await qc.invalidateQueries();
      } catch {
        // The product exists now, so the picture is retried on its own page instead of creating it twice.
        router.replace(`/products/${p.id}?image=failed`);
        return;
      }
    }
    router.dismissTo(`/products?view=${p.id}`);
  };

  const submit = () => {
    setTried(true);
    if (!f.category_id || !f.name_en.trim() || !f.name_rw.trim() || !f.unit.trim() || priceBad || minBad) return;
    const body = {
      category_id: f.category_id,
      name_en: f.name_en.trim(),
      name_rw: f.name_rw.trim(),
      description: f.description.trim() || null,
      unit: f.unit.trim(),
      min_stock: dec(f.min_stock),
      ...(product ? { is_active: f.is_active } : { price: dec(f.price) }),
    };
    action.mutate(body, { onSuccess: finish });
  };

  return (
    <Section>
      {!product ? <PendingProductImage image={image} onChange={setImage} /> : null}
      <FieldRow>
        <Field label={t.products.nameEn} value={f.name_en} onChangeText={set('name_en')} error={req(f.name_en)} />
        <Field label={t.products.nameRw} value={f.name_rw} onChangeText={set('name_rw')} error={req(f.name_rw)} />
      </FieldRow>
      <FieldRow min={150}>
        {categories.isPending ? (
          <ActivityIndicator color={color.brand} />
        ) : (
          <SelectField
            label={t.products.category}
            value={f.category_id}
            options={(categories.data ?? []).filter((c) => c.is_active || c.id === f.category_id).map((c) => ({ value: c.id, label: localName(lang, c) }))}
            onChange={set('category_id')}
            error={tried && !f.category_id ? t.common.required : null}
          />
        )}
        <Field label={t.products.unit} hint={t.products.unitHint} value={f.unit} onChangeText={set('unit')} error={req(f.unit)} />
        <NumField label={t.products.minStock} value={f.min_stock} onChange={set('min_stock')} error={minBad ? t.common.invalidNumber : null} />
        {!product ? (
          <NumField
            label={t.products.price}
            value={f.price}
            onChange={set('price')}
            error={tried && priceBad ? (f.price.trim() ? t.errors.invalid_price : t.common.required) : null}
          />
        ) : null}
      </FieldRow>
      <Field
        label={fill(t.common.optional, { label: t.products.description })}
        value={f.description}
        onChangeText={set('description')}
        multiline
      />
      {product ? <Check label={t.common.active} value={f.is_active} onChange={set('is_active')} /> : null}
      <ActionError error={action.error} />
      <Button label={product ? t.common.save : t.common.create} busy={action.isPending || uploading} onPress={submit} />
    </Section>
  );
}

function SetPrice({ product }: { product: Product }) {
  const { t } = useI18n();
  const [price, setPrice] = useState('');
  const setNew = useAction<{ price: string }>('POST', `/products/${product.id}/prices`);
  const bad = price.trim() !== '' && !priceOk(price);
  return (
    <View style={{ gap: space.sm }}>
      <KV label={t.products.price} value={product.current_price ? money(product.current_price) : t.products.noPrice} strong />
      <NumField label={t.products.setPrice} value={price} onChange={setPrice} error={bad ? t.errors.invalid_price : null} />
      <ActionError error={setNew.error} />
      <Button
        variant="secondary"
        label={t.products.setPrice}
        busy={setNew.isPending}
        disabled={!price.trim() || bad}
        onPress={() => setNew.mutate({ price: dec(price) }, { onSuccess: () => setPrice('') })}
      />
    </View>
  );
}
