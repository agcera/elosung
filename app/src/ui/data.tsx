import { Children, createContext, useEffect, useState, type ReactNode } from 'react';
import { Animated, Modal, Platform, Pressable, ScrollView, StyleSheet, Text, View, type ViewStyle } from 'react-native';
import { SafeAreaView } from 'react-native-safe-area-context';

import { errorText } from '../errors';
import { fill, useI18n } from '../i18n';
import { useReducedMotion } from '../public/motion';
import { color, control, elevation, font, radius, space, touch, type } from '../theme';
import { Icon, type IconName } from './icons';
import { Banner, Button, Card, Field } from './kit';
import { useLayoutKind } from './layout';

export type Tone = 'neutral' | 'info' | 'success' | 'warning' | 'danger';

const tones: Record<Tone, { bg: string; fg: string }> = {
  neutral: { bg: color.canvas, fg: color.text },
  info: { bg: color.brandTint, fg: color.brandDark },
  success: { bg: color.successTint, fg: color.success },
  warning: { bg: color.warningTint, fg: color.warning },
  danger: { bg: color.dangerTint, fg: color.danger },
};

export function Badge({ label, tone = 'neutral' }: { label: string; tone?: Tone }) {
  const c = tones[tone];
  return (
    <View style={[styles.badge, { backgroundColor: c.bg }]}>
      <Text style={[type.small, { color: c.fg, fontFamily: font.medium }]}>{label}</Text>
    </View>
  );
}

/** Status of a document mapped to a colour. */
export function statusTone(status: string): Tone {
  switch (status) {
    case 'POSTED':
    case 'APPROVED':
    case 'PAID':
    case 'CONVERTED':
      return 'success';
    case 'DRAFT':
    case 'PENDING':
    case 'PARTIAL':
    case 'PARTIALLY_CONVERTED':
      return 'warning';
    case 'REVERSED':
    case 'VOIDED':
    case 'REJECTED':
    case 'UNPAID':
    case 'CANCELLED':
      return 'danger';
    default:
      return 'neutral';
  }
}

export function Row({
  title,
  subtitle,
  note,
  value,
  detail,
  badge,
  onPress,
}: {
  title: ReactNode;
  subtitle?: ReactNode;
  /** Free text (description, reason) shown last on one line; open the row for the full text. */
  note?: string | null;
  value?: string;
  detail?: ReactNode;
  badge?: ReactNode;
  onPress?: () => void;
}) {
  const body = (
    <>
      <View style={{ flex: 1, gap: 2 }}>
        <Text style={[type.body, { color: color.ink, fontFamily: font.semibold }]} numberOfLines={1}>
          {title}
        </Text>
        {subtitle ? (
          <Text style={[type.small, { color: color.muted }]} numberOfLines={4}>
            {subtitle}
          </Text>
        ) : null}
        {note ? (
          <Text style={[type.small, { color: color.muted }]} numberOfLines={1}>
            {note}
          </Text>
        ) : null}
      </View>
      <View style={{ alignItems: 'flex-end', gap: 4 }}>
        {value ? <Text style={[type.body, styles.num, { color: color.ink, fontFamily: font.semibold }]}>{value}</Text> : null}
        {detail ? <Text style={[type.small, { color: color.muted }]}>{detail}</Text> : null}
        {badge ? <View>{badge}</View> : null}
      </View>
    </>
  );
  if (!onPress) return <View style={styles.row}>{body}</View>;
  return (
    <Pressable
      accessibilityRole="button"
      onPress={onPress}
      style={(state) => [
        styles.row,
        rowMotion,
        (state as { hovered?: boolean }).hovered && { backgroundColor: color.canvas },
        state.pressed && { backgroundColor: color.brandTint },
      ]}
    >
      {body}
    </Pressable>
  );
}

type EmptyContent = { icon: IconName; title: string; text?: string };

/** Card shown in place of a list that has nothing in it: what is missing, and what fills it. */
export function EmptyState({ icon, title, text, action }: EmptyContent & { action?: ReactNode }) {
  return (
    <View style={[styles.list, styles.empty]}>
      <View style={styles.emptyArt} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
        <View style={[styles.emptyTile, { backgroundColor: color.accentSoft, transform: [{ translateX: -22 }, { rotate: '-12deg' }] }]} />
        <View style={[styles.emptyTile, { backgroundColor: color.canvas, borderWidth: 1, borderColor: color.border, transform: [{ translateX: 22 }, { rotate: '12deg' }] }]} />
        <View style={[styles.emptyTile, { backgroundColor: color.brandTint, borderWidth: 3, borderColor: color.surface }]}>
          <Icon name={icon} size={28} color={color.brand} />
        </View>
      </View>
      <View style={{ gap: space.xs, maxWidth: 420 }}>
        <Text style={[type.heading, { color: color.ink, textAlign: 'center' }]}>{title}</Text>
        {text ? <Text style={[type.body, { color: color.muted, textAlign: 'center' }]}>{text}</Text> : null}
      </View>
      {action}
    </View>
  );
}

/** Card-wrapped list body with loading, error and empty states. */
export function ListBody<T>({
  query,
  items,
  render,
  empty,
  filtered,
}: {
  query: { isPending: boolean; isError: boolean; error: unknown; refetch: () => unknown };
  items: T[] | undefined;
  render: (item: T) => ReactNode;
  empty: EmptyContent;
  /** A search or filter is set, so an empty list means "no match" rather than "nothing yet". */
  filtered?: boolean;
}) {
  const { t } = useI18n();
  if (query.isPending && !items) return <SkeletonList />;
  if (query.isError && !items) return <ErrorRetry error={query.error} onRetry={() => query.refetch()} />;
  if (!items?.length) return filtered ? <EmptyState icon="search" {...t.empty.noMatch} /> : <EmptyState {...empty} />;
  return <View style={styles.list}>{items.map(render)}</View>;
}

export type Column<T> = {
  key: string;
  label: string;
  cell: (item: T) => ReactNode;
  right?: boolean;
  /** Share of the width; 1 by default. */
  flex?: number;
};

/** One product line inside a form section, with its remove button. */
export function LineBox({ title, onRemove, children }: { title: string; onRemove?: () => void; children: ReactNode }) {
  const { t } = useI18n();
  return (
    <View style={styles.lineBox}>
      <View style={styles.sectionHead}>
        <Text style={[type.body, { color: color.ink, fontFamily: font.semibold, flexShrink: 1 }]}>{title}</Text>
        {onRemove ? <Button small variant="ghost" label={t.common.remove} onPress={onRemove} /> : null}
      </View>
      {children}
    </View>
  );
}

/** Text of a table cell; used directly when a cell needs a tone or nested text. */
export function CellText({ children, right, lead, tone }: { children: ReactNode; right?: boolean; lead?: boolean; tone?: Tone }) {
  return (
    <Text
      numberOfLines={2}
      style={[type.body, styles.cellText, { textAlign: right ? 'right' : 'left' }, right && styles.num, lead && styles.cellLead, tone && { color: tones[tone].fg }]}
    >
      {children}
    </Text>
  );
}

/** A list as a table on tablets and desktops, and as `row`s on phones. */
export function TableList<T>({
  query,
  items,
  columns,
  row,
  keyOf,
  onPress,
  empty,
  filtered,
}: {
  query: { isPending: boolean; isError: boolean; error: unknown; refetch: () => unknown };
  items: T[] | undefined;
  columns: Column<T>[];
  row: (item: T) => ReactNode;
  keyOf: (item: T) => string | number;
  onPress?: (item: T) => void;
  empty: EmptyContent;
  filtered?: boolean;
}) {
  const phone = useLayoutKind() === 'phone';
  if (phone || !items?.length) return <ListBody query={query} items={items} render={row} empty={empty} filtered={filtered} />;
  const cells = (item: T) =>
    columns.map((c, i) => {
      const content = c.cell(item);
      const box: ViewStyle = { flex: c.flex ?? 1, alignItems: c.right ? 'flex-end' : 'flex-start', minWidth: 0 };
      return (
        <View key={c.key} role="cell" style={box}>
          {typeof content === 'string' || typeof content === 'number' ? (
            <CellText right={c.right} lead={i === 0}>
              {content}
            </CellText>
          ) : (
            content
          )}
        </View>
      );
    });
  return (
    <View style={styles.list} role="table">
      <View role="row" style={[styles.tableRow, styles.tableHead]}>
        {columns.map((c) => (
          <Text
            key={c.key}
            role="columnheader"
            numberOfLines={1}
            style={[type.small, { flex: c.flex ?? 1, color: color.muted, fontFamily: font.semibold, textAlign: c.right ? 'right' : 'left' }]}
          >
            {c.label}
          </Text>
        ))}
      </View>
      {items.map((item) =>
        onPress ? (
          <Pressable
            key={keyOf(item)}
            role="row"
            onPress={() => onPress(item)}
            style={(state) => [
              styles.tableRow,
              rowMotion,
              (state as { hovered?: boolean }).hovered && { backgroundColor: color.canvas },
              state.pressed && { backgroundColor: color.brandTint },
            ]}
          >
            {cells(item)}
          </Pressable>
        ) : (
          <View key={keyOf(item)} role="row" style={styles.tableRow}>
            {cells(item)}
          </View>
        ),
      )}
    </View>
  );
}

/** True for pickers and dates inside a wide `FilterBar`, which then show their label inside the control. */
export const FilterContext = createContext(false);

/** Search input with its icon; the label is read by screen readers only. */
export function SearchField({ label, hint, value, onChange }: { label: string; hint?: string; value: string; onChange: (v: string) => void }) {
  return (
    <View style={{ justifyContent: 'center' }}>
      <Field label={label} hideLabel placeholder={hint ?? label} value={value} onChangeText={onChange} autoCorrect={false} style={{ paddingLeft: 40 }} />
      <View style={styles.searchIcon}>
        <Icon name="search" size={18} color={color.muted} />
      </View>
    </View>
  );
}

/** Search and filters of a list in one compact strip; on phones the filters fold behind a button. */
export function FilterBar({
  search,
  onSearch,
  hint,
  active = 0,
  children,
  footer,
}: {
  search?: string;
  onSearch?: (v: string) => void;
  hint?: string;
  /** How many filters are set, shown on the phone button. */
  active?: number;
  children?: ReactNode;
  footer?: ReactNode;
}) {
  const { t } = useI18n();
  const phone = useLayoutKind() === 'phone';
  const [open, setOpen] = useState(false);
  const filters = Children.toArray(children);
  const folds = phone && !!onSearch;
  const list = phone ? (
    <View style={styles.filterGrid}>
      {filters.map((f, i) => (
        <View key={i} style={styles.filterCell}>
          {f}
        </View>
      ))}
    </View>
  ) : (
    <FilterContext.Provider value={true}>
      <View style={styles.filterItems}>{filters}</View>
    </FilterContext.Provider>
  );
  return (
    <Card style={{ padding: space.md, gap: space.md }}>
      <View style={[styles.filterItems, phone && !onSearch && { flexDirection: 'column', flexWrap: 'nowrap', alignItems: 'stretch' }]}>
        {onSearch ? (
          <View style={{ flexGrow: 1, flexShrink: 1, flexBasis: phone ? 160 : 240, maxWidth: phone ? undefined : 420 }}>
            <SearchField label={t.common.search} hint={hint} value={search ?? ''} onChange={onSearch} />
          </View>
        ) : null}
        {folds && filters.length ? (
          <Pressable
            accessibilityRole="button"
            accessibilityState={{ expanded: open }}
            onPress={() => setOpen((v) => !v)}
            style={[styles.filterToggle, (open || active > 0) && { borderColor: color.brand, backgroundColor: color.brandTint }]}
          >
            <Icon name="filter" size={18} color={color.brand} />
            <Text style={[type.label, { color: color.brand }]}>{active ? `${t.common.filters} (${active})` : t.common.filters}</Text>
          </Pressable>
        ) : null}
        {!folds && filters.length ? list : null}
      </View>
      {folds && open ? list : null}
      {footer}
    </Card>
  );
}

/** Pulsing grey block standing in for content that is loading. */
export function Skeleton({ width = '100%', height = 14, style }: { width?: number | `${number}%`; height?: number; style?: ViewStyle }) {
  const reduced = useReducedMotion();
  const v = useState(() => new Animated.Value(0.55))[0];
  useEffect(() => {
    if (reduced) return;
    const loop = Animated.loop(
      Animated.sequence([
        Animated.timing(v, { toValue: 1, duration: 700, useNativeDriver: Platform.OS !== 'web' }),
        Animated.timing(v, { toValue: 0.55, duration: 700, useNativeDriver: Platform.OS !== 'web' }),
      ]),
    );
    loop.start();
    return () => loop.stop();
  }, [reduced, v]);
  return <Animated.View style={[{ width, height, borderRadius: 8, backgroundColor: color.border, opacity: v }, style]} />;
}

export function SkeletonList({ rows = 5 }: { rows?: number }) {
  const { t } = useI18n();
  return (
    <View style={styles.list} accessibilityLabel={t.common.loading} accessibilityRole="progressbar">
      {Array.from({ length: rows }, (_, i) => (
        <View key={i} style={[styles.row, { minHeight: 64 }]}>
          <View style={{ flex: 1, gap: 8 }}>
            <Skeleton width="45%" height={14} />
            <Skeleton width="30%" height={10} />
          </View>
          <Skeleton width={72} height={14} />
        </View>
      ))}
    </View>
  );
}

export function ErrorRetry({ error, onRetry }: { error: unknown; onRetry: () => void }) {
  const { t } = useI18n();
  return (
    <View style={{ gap: space.md, alignItems: 'flex-start' }}>
      <Banner tone="danger">{errorText(t, error)}</Banner>
      <Button variant="secondary" label={t.common.retry} onPress={onRetry} />
    </View>
  );
}

/** Shows a request error, if any. */
export function ActionError({ error }: { error: unknown }) {
  const { t } = useI18n();
  if (!error) return null;
  return <Banner tone="danger">{errorText(t, error)}</Banner>;
}

export function Pager({ page, perPage, total, onPage }: { page: number; perPage: number; total: number; onPage: (p: number) => void }) {
  const { t } = useI18n();
  const pages = Math.max(1, Math.ceil(total / perPage));
  if (pages <= 1) return null;
  return (
    <View style={[styles.toolbar, { justifyContent: 'space-between', alignItems: 'center' }]}>
      <Button variant="secondary" label={t.common.previous} disabled={page <= 1} onPress={() => onPage(page - 1)} />
      <Text style={[type.small, { color: color.muted }]}>{fill(t.common.pageOf, { page, pages })}</Text>
      <Button variant="secondary" label={t.common.next} disabled={page >= pages} onPress={() => onPage(page + 1)} />
    </View>
  );
}

export function Section({ title, action, children, style }: { title?: string; action?: ReactNode; children: ReactNode; style?: ViewStyle }) {
  return (
    <Card style={{ gap: space.md, ...style }}>
      {title || action ? (
        <View style={styles.sectionHead}>
          {title ? (
            <Text style={[type.heading, { color: color.ink, flexShrink: 1 }]} accessibilityRole="header">
              {title}
            </Text>
          ) : (
            <View />
          )}
          {action}
        </View>
      ) : null}
      {children}
    </Card>
  );
}

export function KV({ label, value, strong, tone }: { label: string; value: ReactNode; strong?: boolean; tone?: Tone }) {
  return (
    <View style={styles.kv}>
      <Text style={[type.body, { color: color.muted, flexShrink: 0 }]}>{label}</Text>
      {typeof value === 'string' || typeof value === 'number' ? (
        <Text style={[type.body, styles.num, { color: tone ? tones[tone].fg : color.ink, textAlign: 'right', flexShrink: 1, fontFamily: strong ? font.bold : font.body }]}>
          {value}
        </Text>
      ) : (
        value
      )}
    </View>
  );
}

export function Toolbar({ children, style }: { children: ReactNode; style?: ViewStyle }) {
  return <View style={[styles.toolbar, style]}>{children}</View>;
}

/** Single choice shown as a row of chips. */
export function Segmented<V extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label?: string;
  value: V;
  /** `danger` shows the option in red, for debts. */
  options: { value: V; label: string; danger?: boolean }[];
  onChange: (v: V) => void;
}) {
  return (
    <View style={{ gap: space.xs }}>
      {label ? <Text style={[type.label, { color: color.text }]}>{label}</Text> : null}
      <View accessibilityRole="radiogroup" accessibilityLabel={label} style={styles.chips}>
        {options.map((o) => {
          const on = o.value === value;
          const main = o.danger ? color.danger : color.brand;
          return (
            <Pressable
              key={o.value}
              accessibilityRole="radio"
              accessibilityState={{ checked: on }}
              onPress={() => onChange(o.value)}
              style={[styles.chip, o.danger && { borderColor: color.danger }, on && { backgroundColor: main, borderColor: main }]}
            >
              <Text style={[type.label, { color: on ? '#FFFFFF' : o.danger ? color.danger : color.text }]}>{o.label}</Text>
            </Pressable>
          );
        })}
      </View>
    </View>
  );
}

/** A reverse/void button that is greyed out, with the reason shown, when the action would be refused. */
export function ReverseButton({ label, blocked, onPress }: { label: string; blocked?: string | null; onPress: () => void }) {
  return (
    <View style={{ gap: space.xs, maxWidth: 360 }}>
      <Button variant="danger" label={label} onPress={onPress} disabled={!!blocked} />
      {blocked ? <Text style={[type.small, { color: color.muted }]}>{blocked}</Text> : null}
    </View>
  );
}

export function Check({ label, value, onChange, tint }: { label: string; value: boolean; onChange: (v: boolean) => void; tint?: string }) {
  return (
    <Pressable
      accessibilityRole="checkbox"
      accessibilityState={{ checked: value }}
      onPress={() => onChange(!value)}
      style={{ flexDirection: 'row', alignItems: 'center', gap: space.sm, minHeight: control }}
    >
      <View style={[styles.box, value && { backgroundColor: color.brand, borderColor: color.brand }]}>
        {value ? <Text style={{ color: '#fff', fontFamily: font.bold, lineHeight: 16 }}>✓</Text> : null}
      </View>
      <Text style={[type.body, { color: tint ?? color.text, flexShrink: 1 }]}>{label}</Text>
    </Pressable>
  );
}

/** Bottom sheet on phones, centred dialog on wider screens. */
export function Sheet({ visible, title, onClose, children }: { visible: boolean; title: string; onClose: () => void; children: ReactNode }) {
  const { t } = useI18n();
  return (
    <Modal visible={visible} transparent animationType="fade" onRequestClose={onClose}>
      <View style={styles.backdrop}>
        <Pressable style={StyleSheet.absoluteFill} onPress={onClose} accessibilityLabel={t.common.close} />
        <View style={styles.sheet} accessibilityViewIsModal>
          <SafeAreaView edges={['bottom']} style={{ gap: space.md, flexShrink: 1 }}>
            <View style={styles.sectionHead}>
              <Text style={[type.heading, { color: color.ink, flexShrink: 1 }]} accessibilityRole="header">
                {title}
              </Text>
              <Button small variant="ghost" label={t.common.close} onPress={onClose} />
            </View>
            <ScrollView keyboardShouldPersistTaps="handled" contentContainerStyle={{ gap: space.md }}>
              {children}
            </ScrollView>
          </SafeAreaView>
        </View>
      </View>
    </Modal>
  );
}

/** Confirmation that asks for a reason (reversals, voids, rejections). */
export function ReasonDialog({
  visible,
  title,
  intro,
  confirmLabel,
  busy,
  error,
  onConfirm,
  onClose,
  needsReason = true,
}: {
  visible: boolean;
  title: string;
  intro?: string;
  confirmLabel: string;
  busy?: boolean;
  error?: unknown;
  onConfirm: (reason: string) => void;
  onClose: () => void;
  needsReason?: boolean;
}) {
  const { t } = useI18n();
  const [reason, setReason] = useState('');
  return (
    <Sheet visible={visible} title={title} onClose={onClose}>
      {intro ? <Text style={[type.body, { color: color.text }]}>{intro}</Text> : null}
      {needsReason ? <Field label={t.common.reason} hint={t.common.reasonHint} value={reason} onChangeText={setReason} multiline /> : null}
      <ActionError error={error} />
      <Button
        variant="danger"
        label={confirmLabel}
        busy={busy}
        disabled={needsReason && !reason.trim()}
        onPress={() => onConfirm(reason.trim())}
      />
    </Sheet>
  );
}

const styles = StyleSheet.create({
  badge: { alignSelf: 'flex-start', paddingHorizontal: space.sm + 2, paddingVertical: 2, borderRadius: 999 },
  row: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: space.md,
    paddingVertical: space.md,
    paddingHorizontal: space.lg,
    minHeight: touch,
    borderBottomWidth: StyleSheet.hairlineWidth,
    borderBottomColor: color.border,
    backgroundColor: color.surface,
  },
  list: { borderRadius: radius.md, borderWidth: 1, borderColor: color.border, overflow: 'hidden', backgroundColor: color.surface, ...elevation },
  empty: { alignItems: 'center', gap: space.lg, paddingVertical: 48, paddingHorizontal: space.xl },
  emptyArt: { width: 130, height: 84, alignItems: 'center', justifyContent: 'center' },
  emptyTile: { position: 'absolute', width: 68, height: 68, borderRadius: radius.lg, alignItems: 'center', justifyContent: 'center' },
  lineBox: { gap: space.sm, padding: space.md, borderWidth: 1, borderColor: color.border, borderRadius: radius.md },
  tableRow: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: space.xl,
    paddingVertical: 10,
    paddingHorizontal: space.lg,
    minHeight: 46,
    borderBottomWidth: StyleSheet.hairlineWidth,
    borderBottomColor: color.border,
  },
  tableHead: { minHeight: 38, paddingVertical: space.sm, backgroundColor: color.canvas },
  cellText: { fontSize: 14, lineHeight: 20, color: color.text },
  cellLead: { color: color.ink, fontFamily: font.semibold },
  filterItems: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', columnGap: space.lg, rowGap: space.sm, flexShrink: 1 },
  filterGrid: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'flex-end', gap: space.md },
  filterCell: { flexGrow: 1, flexShrink: 1, flexBasis: 130, minWidth: 0 },
  filterToggle: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 6,
    minHeight: control,
    paddingHorizontal: space.md,
    borderRadius: radius.md,
    borderWidth: 1,
    borderColor: color.border,
  },
  searchIcon: { position: 'absolute', left: 12, pointerEvents: 'none' },
  num: { fontVariant: ['tabular-nums'] },
  sectionHead: { flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between', gap: space.md },
  kv: { flexDirection: 'row', justifyContent: 'space-between', gap: space.lg, paddingVertical: 2 },
  toolbar: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'flex-start', gap: space.sm },
  chips: { flexDirection: 'row', flexWrap: 'wrap', gap: space.sm },
  chip: {
    minHeight: 40,
    paddingHorizontal: space.lg,
    borderRadius: 999,
    borderWidth: 1,
    borderColor: color.border,
    backgroundColor: color.surface,
    justifyContent: 'center',
  },
  box: {
    width: 22,
    height: 22,
    borderRadius: radius.sm,
    borderWidth: 1.5,
    borderColor: color.muted,
    alignItems: 'center',
    justifyContent: 'center',
  },
  backdrop: { flex: 1, backgroundColor: 'rgba(6,38,28,0.45)', justifyContent: 'center', alignItems: 'center', padding: space.lg },
  sheet: {
    width: '100%',
    maxWidth: 560,
    maxHeight: '90%',
    backgroundColor: color.surface,
    borderRadius: radius.lg,
    padding: space.lg,
    ...elevation,
  },
});

const rowMotion = Platform.OS === 'web' ? ({ transitionProperty: 'background-color', transitionDuration: '150ms' } as object) : null;
