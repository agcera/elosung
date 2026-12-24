import * as ImagePicker from 'expo-image-picker';
import { useQueryClient } from '@tanstack/react-query';
import { useState, type ReactNode } from 'react';
import { Image, Platform, View, type ViewStyle } from 'react-native';

import { api, API_URL } from '../api/client';
import { readPicked } from '../api/pickedFile';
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
  return <PhotoFrame uri={imageKey ? productImageUrl(productId, imageKey) : null} label={label} style={style} />;
}

function PhotoFrame({ uri, label, style }: { uri: string | null; label: string; style?: ViewStyle }) {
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
      {uri ? (
        <Image
          source={{ uri }}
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

export type PickedImage = { uri: string; blob: Blob; mimeType: string };

async function pickImage(): Promise<PickedImage | null> {
  const picked = await ImagePicker.launchImageLibraryAsync({
    mediaTypes: ['images'],
    allowsEditing: Platform.OS !== 'web',
    aspect: [1, 1],
    quality: 0.8,
  });
  const asset = picked.canceled ? null : picked.assets[0];
  if (!asset) return null;
  const blob = await readPicked(asset);
  if (blob.size > MAX_IMAGE_BYTES) throw new ImageTooLarge();
  return { uri: asset.uri, blob, mimeType: blob.type || asset.mimeType || 'application/octet-stream' };
}

export const uploadProductImage = (productId: string, image: PickedImage) =>
  api(`/products/${productId}/image`, { method: 'PUT', body: image.blob, headers: { 'Content-Type': image.mimeType } });

/** Picture chosen on the new product form; uploaded once the product exists. */
export function PendingProductImage({ image, onChange }: { image: PickedImage | null; onChange: (i: PickedImage | null) => void }) {
  const { t } = useI18n();
  const [error, setError] = useState<unknown>(null);
  const choose = async () => {
    setError(null);
    try {
      const picked = await pickImage();
      if (picked) onChange(picked);
    } catch (e) {
      setError(e);
    }
  };
  return (
    <ImageControls
      photo={<PhotoFrame uri={image?.uri ?? null} label={t.products.image} style={{ width: 120 }} />}
      hasImage={!!image}
      error={error}
      onChoose={choose}
      onRemove={() => onChange(null)}
    />
  );
}

function ImageControls({
  photo,
  hasImage,
  busy = false,
  error,
  onChoose,
  onRemove,
}: {
  photo: ReactNode;
  hasImage: boolean;
  busy?: boolean;
  error: unknown;
  onChoose: () => void;
  onRemove: () => void;
}) {
  const { t } = useI18n();
  return (
    <View style={{ flexDirection: 'row', gap: space.lg, alignItems: 'center' }}>
      {photo}
      <View style={{ gap: space.sm, flex: 1, alignItems: 'flex-start' }}>
        <Button variant="secondary" label={hasImage ? t.products.replaceImage : t.products.addImage} busy={busy} onPress={onChoose} />
        {hasImage ? <Button variant="ghost" label={t.products.removeImage} disabled={busy} onPress={onRemove} /> : null}
        {error instanceof ImageTooLarge ? <Banner tone="danger">{t.products.imageTooLarge}</Banner> : <ActionError error={error} />}
      </View>
    </View>
  );
}

/** Admin control: choose, replace or remove the product picture. */
export function ProductImageEditor({ productId, imageKey, label }: { productId: string; imageKey: string | null; label: string }) {
  const qc = useQueryClient();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);

  async function run(work: () => Promise<unknown>) {
    setBusy(true);
    setError(null);
    try {
      await work();
      await qc.invalidateQueries();
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  }

  return (
    <ImageControls
      photo={<ProductPhoto productId={productId} imageKey={imageKey} label={label} style={{ width: 120 }} />}
      hasImage={!!imageKey}
      busy={busy}
      error={error}
      onChoose={() =>
        run(async () => {
          const picked = await pickImage();
          if (picked) await uploadProductImage(productId, picked);
        })
      }
      onRemove={() => run(() => api(`/products/${productId}/image`, { method: 'DELETE' }))}
    />
  );
}
