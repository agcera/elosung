import * as ImagePicker from 'expo-image-picker';
import { useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { Image, Platform, View, type ViewStyle } from 'react-native';

import { api, API_URL } from '../api/client';
import { useI18n } from '../i18n';
import { color, radius, space } from '../theme';
import { ActionError } from './data';
import { Icon } from './icons';
import { Banner, Button } from './kit';

export const MAX_IMAGE_BYTES = 5 * 1024 * 1024;

export function productImageUrl(productId: string, imageKey: string): string {
  return `${API_URL}/public/products/${productId}/image?v=${imageKey}`;
}

/** The product's picture, or a neutral placeholder when it has none. */
export function ProductPhoto({
  productId,
  imageKey,
  label,
  style,
}: {
  productId: string;
  imageKey: string | null;
  label: string;
  style?: ViewStyle;
}) {
  return (
    <View
      style={[
        {
          aspectRatio: 1,
          borderRadius: radius.md,
          backgroundColor: color.brandTint,
          overflow: 'hidden',
          alignItems: 'center',
          justifyContent: 'center',
        },
        style,
      ]}
    >
      {imageKey ? (
        <Image
          source={{ uri: productImageUrl(productId, imageKey) }}
          accessibilityLabel={label}
          resizeMode="cover"
          style={{ width: '100%', height: '100%' }}
        />
      ) : (
        <Icon name="products" color={color.muted} />
      )}
    </View>
  );
}

class ImageTooLarge extends Error {}

/** Admin control: choose, replace or remove the product picture. */
export function ProductImageEditor({ productId, imageKey, label }: { productId: string; imageKey: string | null; label: string }) {
  const { t } = useI18n();
  const qc = useQueryClient();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const [tooLarge, setTooLarge] = useState(false);

  async function run(work: () => Promise<unknown>) {
    setBusy(true);
    setError(null);
    setTooLarge(false);
    try {
      await work();
      await qc.invalidateQueries();
    } catch (e) {
      if (e instanceof ImageTooLarge) setTooLarge(true);
      else setError(e);
    } finally {
      setBusy(false);
    }
  }

  const choose = () =>
    run(async () => {
      const picked = await ImagePicker.launchImageLibraryAsync({
        mediaTypes: ['images'],
        allowsEditing: Platform.OS !== 'web',
        aspect: [1, 1],
        quality: 0.8,
      });
      if (picked.canceled || !picked.assets[0]) return;
      const blob = await (await fetch(picked.assets[0].uri)).blob();
      if (blob.size > MAX_IMAGE_BYTES) throw new ImageTooLarge();
      await api(`/products/${productId}/image`, {
        method: 'PUT',
        body: blob,
        headers: { 'Content-Type': blob.type || picked.assets[0].mimeType || 'application/octet-stream' },
      });
    });

  const remove = () => run(() => api(`/products/${productId}/image`, { method: 'DELETE' }));

  return (
    <View style={{ flexDirection: 'row', gap: space.lg, alignItems: 'center', flexWrap: 'wrap' }}>
      <ProductPhoto productId={productId} imageKey={imageKey} label={label} style={{ width: 120 }} />
      <View style={{ gap: space.sm, flexShrink: 1 }}>
        <Button variant="secondary" label={imageKey ? t.products.replaceImage : t.products.addImage} busy={busy} onPress={choose} />
        {imageKey ? <Button variant="ghost" label={t.products.removeImage} disabled={busy} onPress={remove} /> : null}
        {tooLarge ? <Banner tone="danger">{t.products.imageTooLarge}</Banner> : null}
        <ActionError error={error} />
      </View>
    </View>
  );
}
