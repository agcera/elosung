import { useState } from 'react';
import { ActivityIndicator, Pressable, Text, View } from 'react-native';

import { qs } from '../api/client';
import { useApi } from '../api/hooks';
import type { Page, Store } from '../api/types';
import { useI18n, type Language } from '../i18n';
import { color, radius, space, touch, type } from '../theme';
import { Row, Segmented, Sheet } from './data';
import { Field } from './kit';

/** Decimal as typed by a person: digits with an optional dot or comma fraction. */
export function isDecimal(s: string, allowNegative = false): boolean {
  return (allowNegative ? /^-?\d+([.,]\d+)?$/ : /^\d+([.,]\d+)?$/).test(s.trim());
}

/** Normalises a typed decimal for the API (comma → dot). */
export const dec = (s: string) => s.trim().replace(',', '.');

export function isDate(s: string): boolean {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(s)) return false;
  const d = new Date(`${s}T00:00:00Z`);
  return !Number.isNaN(d.getTime()) && d.toISOString().startsWith(s);
}

/** Today's date in Kigali (UTC+2) as YYYY-MM-DD. */
export function today(offsetDays = 0): string {
  const d = new Date(Date.now() + 2 * 3600_000 + offsetDays * 86_400_000);
  return d.toISOString().slice(0, 10);
}

/** First day of the current month in Kigali. */
export function monthStart(): string {
  return `${today().slice(0, 8)}01`;
}

export function NumField({
  label,
  value,
  onChange,
  error,
  hint,
  allowNegative,
}: {
  label: string;
  value: string;
  onChange: (v: string) => void;
  error?: string | null;
  hint?: string;
  allowNegative?: boolean;
}) {
  return (
    <Field
      label={label}
      value={value}
      onChangeText={onChange}
      keyboardType={allowNegative ? 'numbers-and-punctuation' : 'decimal-pad'}
      inputMode="decimal"
      error={error}
      hint={hint}
    />
  );
}

export function DateField({ label, value, onChange, error }: { label: string; value: string; onChange: (v: string) => void; error?: string | null }) {
  const { t } = useI18n();
  const bad = value !== '' && !isDate(value);
  return (
    <Field
      label={label}
      value={value}
      onChangeText={onChange}
      placeholder="YYYY-MM-DD"
      autoCapitalize="none"
      autoCorrect={false}
      maxLength={10}
      error={error ?? (bad ? t.common.invalidDate : null)}
    />
  );
}

/** Field that opens a searchable list from the API. */
export function PickField<T>({
  label,
  display,
  path,
  title,
  subtitle,
  onPick,
  error,
  placeholder,
}: {
  label: string;
  display: string | null;
  path: (q: string) => string;
  title: (item: T) => string;
  subtitle?: (item: T) => string | null;
  onPick: (item: T) => void;
  error?: string | null;
  placeholder?: string;
}) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState('');
  const query = useApi<Page<T> | T[]>(open ? path(q.trim()) : null);
  const items = Array.isArray(query.data) ? query.data : query.data?.items;

  return (
    <View style={{ gap: space.xs }}>
      <Text style={[type.label, { color: color.text }]}>{label}</Text>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={label}
        accessibilityHint={display ?? undefined}
        onPress={() => setOpen(true)}
        style={{
          minHeight: touch,
          borderWidth: 1,
          borderColor: error ? color.danger : color.border,
          borderRadius: radius.md,
          paddingHorizontal: space.md,
          justifyContent: 'center',
          backgroundColor: color.surface,
        }}
      >
        <Text style={[type.body, { color: display ? color.ink : color.muted }]} numberOfLines={1}>
          {display ?? placeholder ?? t.common.choose}
        </Text>
      </Pressable>
      {error ? <Text style={[type.small, { color: color.danger }]}>{error}</Text> : null}
      <Sheet visible={open} title={label} onClose={() => setOpen(false)}>
        <Field label={t.common.search} value={q} onChangeText={setQ} autoFocus autoCorrect={false} />
        {query.isPending ? (
          <ActivityIndicator color={color.brand} />
        ) : !items?.length ? (
          <Text style={[type.body, { color: color.muted }]}>{t.common.noMatch}</Text>
        ) : (
          <View style={{ borderRadius: radius.md, borderWidth: 1, borderColor: color.border, overflow: 'hidden' }}>
            {items.map((item, i) => (
              <Row
                key={i}
                title={title(item)}
                subtitle={subtitle?.(item)}
                onPress={() => {
                  onPick(item);
                  setOpen(false);
                  setQ('');
                }}
              />
            ))}
          </View>
        )}
      </Sheet>
    </View>
  );
}

export function useStores() {
  return useApi<Store[]>('/stores');
}

/** Store choice for admins; `allowAll` adds an "all stores" option with value ''. */
export function StoreSelect({
  value,
  onChange,
  allowAll,
  label,
}: {
  value: string;
  onChange: (id: string) => void;
  allowAll?: boolean;
  label?: string;
}) {
  const { t } = useI18n();
  const stores = useStores();
  const options = [
    ...(allowAll ? [{ value: '', label: t.common.allStores }] : []),
    ...(stores.data ?? []).filter((s) => s.is_active).map((s) => ({ value: s.id, label: s.name })),
  ];
  if (stores.isPending) return <ActivityIndicator color={color.brand} />;
  return <Segmented label={label ?? t.common.store} value={value} options={options} onChange={onChange} />;
}

/** Product search path for pickers. */
export const productSearch = (q: string, storeId?: string) => `/products${qs({ q, store_id: storeId, per_page: 20 })}`;

export function localName(lang: Language, x: { name_en?: string; name_rw?: string; product_name_en?: string; product_name_rw?: string }) {
  return lang === 'rw' ? (x.name_rw ?? x.product_name_rw ?? '') : (x.name_en ?? x.product_name_en ?? '');
}
