import { useContext, useState } from 'react';
import { ActivityIndicator, Pressable, Text, View } from 'react-native';

import { qs } from '../api/client';
import { useApi, useSearchTerm } from '../api/hooks';
import type { Page, Store } from '../api/types';
import { fill, useI18n, type Language } from '../i18n';
import { color, control, font, radius, space, type } from '../theme';
import { Check, FilterContext, Row, Sheet } from './data';
import { DateInput } from './DateInput';
import { Icon } from './icons';
import { Button, Field } from './kit';

/** Decimal as typed by a person: digits with an optional dot or comma fraction. */
export function isDecimal(s: string, allowNegative = false): boolean {
  return (allowNegative ? /^-?\d+([.,]\d+)?$/ : /^\d+([.,]\d+)?$/).test(s.trim());
}

/** Normalises a typed decimal for the API (comma → dot). */
export const dec = (s: string) => s.trim().replace(',', '.');

/** Money as whole cents, so sums and comparisons are exact; 0 for anything that is not a number. */
export const cents = (s: string | number | null | undefined) => {
  const n = Math.round(Number(typeof s === 'string' ? dec(s) : (s ?? 0)) * 100);
  return Number.isFinite(n) ? n : 0;
};

/** Cents as an API decimal: `150050` → `1500.50`, `150000` → `1500`. */
export const fromCents = (n: number) => (n % 100 === 0 ? String(n / 100) : (n / 100).toFixed(2));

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

/** From and To date fields for a filter, each limited by the other; an array, so `FilterBar` lays out each one. */
export function dateRange(
  t: ReturnType<typeof useI18n>['t'],
  { from, to, onFrom, onTo }: { from: string; to: string; onFrom: (v: string) => void; onTo: (v: string) => void },
) {
  return [
    <DateField key="from" label={t.common.from} value={from} onChange={onFrom} max={isDate(to) ? to : today()} />,
    <DateField key="to" label={t.common.to} value={to} onChange={onTo} min={isDate(from) ? from : undefined} max={today()} />,
  ];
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
  const inFilter = useContext(FilterContext);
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
      {inFilter ? (
        <View style={{ flexDirection: 'row', alignItems: 'center', gap: space.sm }}>
          <Text style={[type.small, { color: color.muted }]}>{label}</Text>
          <View style={{ width: 160 }}>
            <DateInput label={label} value={value} onChange={onChange} min={min} max={max} invalid={!!message} />
          </View>
        </View>
      ) : (
        <>
          <Text style={[type.label, { color: color.text }]}>{label}</Text>
          <DateInput label={label} value={value} onChange={onChange} min={min} max={max} invalid={!!message} />
        </>
      )}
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
  options: { value: V; label: string; tint?: string }[];
  onChange: (v: V) => void;
  error?: string | null;
  placeholder?: string;
}) {
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState('');
  const needle = q.trim().toLowerCase();
  const items = needle ? options.filter((o) => o.label.toLowerCase().includes(needle)) : options;
  const chosen = options.find((o) => o.value === value);
  return (
    <PickerShell
      label={label}
      display={chosen?.label ?? null}
      tint={chosen?.tint}
      tintOf={(o) => o.tint}
      searchable={options.length > 7}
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

/** The closed state of a picker: a field that opens a dialog, with a drop-down arrow. */
function PickTrigger({
  label,
  display,
  placeholder,
  error,
  tint,
  onPress,
}: {
  label: string;
  display: string | null;
  placeholder?: string;
  error?: string | null;
  tint?: string;
  onPress: () => void;
}) {
  const { t } = useI18n();
  const inFilter = useContext(FilterContext);
  return (
    <>
      {inFilter ? null : <Text style={[type.label, { color: color.text }]}>{label}</Text>}
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={label}
        accessibilityHint={display ?? undefined}
        onPress={onPress}
        style={{
          minHeight: control,
          borderWidth: 1,
          borderColor: error ? color.danger : color.border,
          borderRadius: radius.md,
          paddingHorizontal: space.md,
          flexDirection: 'row',
          alignItems: 'center',
          gap: space.sm,
          backgroundColor: color.surface,
        }}
      >
        {inFilter ? <Text style={[type.small, { color: color.muted }]}>{label}</Text> : null}
        <Text
          style={[type.body, { flexShrink: 1, flexGrow: 1, color: tint ?? (display ? color.ink : color.muted) }, tint ? { fontFamily: font.semibold } : null]}
          numberOfLines={1}
        >
          {display ?? placeholder ?? t.common.choose}
        </Text>
        <Icon name="chevronDown" size={18} color={color.muted} />
      </Pressable>
      {error ? <Text style={[type.small, { color: color.danger }]}>{error}</Text> : null}
    </>
  );
}

function PickerShell<T>({
  label,
  display,
  tint,
  tintOf,
  searchable = true,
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
  tint?: string;
  tintOf?: (item: T) => string | undefined;
  searchable?: boolean;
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
      <PickTrigger label={label} display={display} placeholder={placeholder} error={error} tint={tint} onPress={() => setOpen(true)} />
      <Sheet visible={open} title={label} onClose={() => setOpen(false)}>
        {searchable ? <Field label={t.common.search} value={q} onChangeText={setQ} autoFocus autoCorrect={false} /> : null}
        {loading ? (
          <ActivityIndicator color={color.brand} />
        ) : !items?.length ? (
          <Text style={[type.body, { color: color.muted }]}>{t.common.noMatch}</Text>
        ) : (
          <View style={{ borderRadius: radius.md, borderWidth: 1, borderColor: color.border, overflow: 'hidden' }}>
            {items.map((item, i) => (
              <Row
                key={i}
                title={tintOf?.(item) ? <Text style={{ color: tintOf(item) }}>{title(item)}</Text> : title(item)}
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

/**
 * Store choice for admins; `allowAll` adds an "all stores" option with value ''. `branchesOnly`
 * leaves out the main store, which takes no sales, payments or expenses.
 */
export function StoreSelect({
  value,
  onChange,
  allowAll,
  branchesOnly,
  label,
  error,
}: {
  value: string;
  onChange: (id: string) => void;
  allowAll?: boolean;
  branchesOnly?: boolean;
  label?: string;
  error?: string | null;
}) {
  const { t } = useI18n();
  const stores = useStores();
  const options = [
    ...(allowAll ? [{ value: '', label: t.common.allStores }] : []),
    ...(stores.data ?? [])
      .filter((s) => s.is_active && !(branchesOnly && s.store_type === 'MAIN'))
      .map((s) => ({ value: s.id, label: s.name, tint: s.store_type === 'MAIN' ? color.mainStore : undefined })),
  ];
  if (stores.isPending) return <ActivityIndicator color={color.brand} />;
  return <SelectField label={label ?? t.common.store} value={value} options={options} onChange={onChange} error={error} />;
}

/** Filter on any number of stores; none chosen means all. */
export function StoreMultiSelect({ values, onChange }: { values: string[]; onChange: (ids: string[]) => void }) {
  const { t } = useI18n();
  const stores = useStores();
  const [open, setOpen] = useState(false);
  const all = (stores.data ?? []).filter((s) => s.is_active);
  const chosen = all.filter((s) => values.includes(s.id));
  const display = !chosen.length ? t.common.allStores : chosen.length === 1 ? chosen[0].name : fill(t.common.nStores, { count: chosen.length });
  return (
    <View style={{ gap: space.xs }}>
      <PickTrigger label={t.common.stores} display={display} onPress={() => setOpen(true)} />
      <Sheet visible={open} title={t.common.stores} onClose={() => setOpen(false)}>
        <View>
          {all.map((s) => (
            <Check
              key={s.id}
              label={s.name}
              tint={s.store_type === 'MAIN' ? color.mainStore : undefined}
              value={values.includes(s.id)}
              onChange={(on) => onChange(on ? [...values, s.id] : values.filter((v) => v !== s.id))}
            />
          ))}
        </View>
        <View style={{ flexDirection: 'row', gap: space.sm }}>
          <Button label={t.common.done} onPress={() => setOpen(false)} />
          {values.length ? <Button variant="secondary" label={t.common.allStores} onPress={() => onChange([])} /> : null}
        </View>
      </Sheet>
    </View>
  );
}

/** Product search path for pickers. */
export const productSearch = (q: string, storeId?: string) => `/products${qs({ q, store_id: storeId, per_page: 20 })}`;

export function localName(lang: Language, x: { name_en?: string; name_rw?: string; product_name_en?: string; product_name_rw?: string }) {
  return lang === 'rw' ? (x.name_rw ?? x.product_name_rw ?? '') : (x.name_en ?? x.product_name_en ?? '');
}
