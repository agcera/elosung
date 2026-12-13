import { useState } from 'react';
import { ActivityIndicator, Pressable, Text, View } from 'react-native';

import { qs } from '../api/client';
import { useApi, useSearchTerm } from '../api/hooks';
import type { Page, Store } from '../api/types';
import { fill, useI18n, type Language } from '../i18n';
import { color, radius, space, touch, type } from '../theme';
import { Row, Sheet } from './data';
import { DateInput } from './DateInput';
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

/** Why a YYYY-MM-DD value is not acceptable, or null when it is. */
export function dateProblem(value: string, min?: string, max?: string): 'invalid' | 'early' | 'late' | null {
  if (!isDate(value)) return 'invalid';
  if (min && isDate(min) && value < min) return 'early';
  if (max && isDate(max) && value > max) return 'late';
  return null;
}

/** A from..to filter: both valid, in order, and not past today. */
export function rangeOk(from: string, to: string) {
  return !dateProblem(from, undefined, to) && !dateProblem(to, from, today());
}

/** From and To date fields for a filter, each limited by the other. */
export function DateRange({ from, to, onFrom, onTo }: { from: string; to: string; onFrom: (v: string) => void; onTo: (v: string) => void }) {
  const { t } = useI18n();
  return (
    <>
      <DateField label={t.common.from} value={from} onChange={onFrom} max={isDate(to) ? to : today()} />
      <DateField label={t.common.to} value={to} onChange={onTo} min={isDate(from) ? from : undefined} max={today()} />
    </>
  );
}

export function DateField({
  label,
  value,
  onChange,
  error,
  min,
  max,
}: {
  label: string;
  value: string;
  onChange: (v: string) => void;
  error?: string | null;
  min?: string;
  max?: string;
}) {
  const { t } = useI18n();
  const problem = value === '' ? null : dateProblem(value, min, max);
  const message =
    error ??
    (problem === 'invalid'
      ? t.common.invalidDate
      : problem === 'early'
        ? fill(t.common.dateTooEarly, { date: min ?? '' })
        : problem === 'late'
          ? fill(t.common.dateTooLate, { date: max ?? '' })
          : null);
  return (
    <View style={{ gap: space.xs }}>
      <Text style={[type.label, { color: color.text }]}>{label}</Text>
      <DateInput label={label} value={value} onChange={onChange} min={min} max={max} invalid={!!message} />
      {message ? (
        <Text style={[type.small, { color: color.danger }]} accessibilityLiveRegion="polite">
          {message}
        </Text>
      ) : null}
    </View>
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
  exclude,
}: {
  label: string;
  display: string | null;
  path: (q: string) => string;
  title: (item: T) => string;
  subtitle?: (item: T) => string | null;
  onPick: (item: T) => void;
  error?: string | null;
  placeholder?: string;
  /** Hides items already chosen elsewhere in the form. */
  exclude?: (item: T) => boolean;
}) {
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState('');
  const search = useSearchTerm(q);
  const query = useApi<Page<T> | T[]>(open ? path(search) : null);
  const all = Array.isArray(query.data) ? query.data : query.data?.items;
  const items = exclude ? all?.filter((i) => !exclude(i)) : all;
  return (
    <PickerShell
      label={label}
      display={display}
      error={error}
      placeholder={placeholder}
      open={open}
      setOpen={setOpen}
      q={q}
      setQ={setQ}
      loading={query.isPending}
      items={items}
      title={title}
      subtitle={subtitle}
      onPick={onPick}
    />
  );
}

/** Searchable single choice from a fixed list of options. */
export function SelectField<V extends string>({
  label,
  value,
  options,
  onChange,
  error,
  placeholder,
}: {
  label: string;
  value: V | '';
  options: { value: V; label: string }[];
  onChange: (v: V) => void;
  error?: string | null;
  placeholder?: string;
}) {
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState('');
  const needle = q.trim().toLowerCase();
  const items = needle ? options.filter((o) => o.label.toLowerCase().includes(needle)) : options;
  return (
    <PickerShell
      label={label}
      display={options.find((o) => o.value === value)?.label ?? null}
      error={error}
      placeholder={placeholder}
      open={open}
      setOpen={setOpen}
      q={q}
      setQ={setQ}
      loading={false}
      items={items}
      title={(o) => o.label}
      onPick={(o) => onChange(o.value)}
    />
  );
}

function PickerShell<T>({
  label,
  display,
  error,
  placeholder,
  open,
  setOpen,
  q,
  setQ,
  loading,
  items,
  title,
  subtitle,
  onPick,
}: {
  label: string;
  display: string | null;
  error?: string | null;
  placeholder?: string;
  open: boolean;
  setOpen: (v: boolean) => void;
  q: string;
  setQ: (v: string) => void;
  loading: boolean;
  items: T[] | undefined;
  title: (item: T) => string;
  subtitle?: (item: T) => string | null;
  onPick: (item: T) => void;
}) {
  const { t } = useI18n();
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
        {loading ? (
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
  return <SelectField label={label ?? t.common.store} value={value} options={options} onChange={onChange} />;
}

/** Product search path for pickers. */
export const productSearch = (q: string, storeId?: string) => `/products${qs({ q, store_id: storeId, per_page: 20 })}`;

export function localName(lang: Language, x: { name_en?: string; name_rw?: string; product_name_en?: string; product_name_rw?: string }) {
  return lang === 'rw' ? (x.name_rw ?? x.product_name_rw ?? '') : (x.name_en ?? x.product_name_en ?? '');
}
