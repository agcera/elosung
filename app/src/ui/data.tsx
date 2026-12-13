import { useEffect, useState, type ReactNode } from 'react';
import { Animated, Modal, Platform, Pressable, ScrollView, StyleSheet, Text, View, type ViewStyle } from 'react-native';
import { SafeAreaView } from 'react-native-safe-area-context';

import { errorText } from '../errors';
import { fill, useI18n } from '../i18n';
import { useReducedMotion } from '../public/motion';
import { color, elevation, font, radius, space, touch, type } from '../theme';
import { Banner, Button, Card, Field } from './kit';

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
  title: string;
  subtitle?: string | null;
  /** Free text (description, reason) shown last on one line; open the row for the full text. */
  note?: string | null;
  value?: string;
  detail?: string | null;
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
        {badge}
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

/** Card-wrapped list body with loading, error and empty states. */
export function ListBody<T>({
  query,
  items,
  render,
  empty,
}: {
  query: { isPending: boolean; isError: boolean; error: unknown; refetch: () => unknown };
  items: T[] | undefined;
  render: (item: T) => ReactNode;
  empty?: string;
}) {
  const { t } = useI18n();
  if (query.isPending && !items) return <SkeletonList />;
  if (query.isError && !items) return <ErrorRetry error={query.error} onRetry={() => query.refetch()} />;
  if (!items?.length) return <Text style={[type.body, { color: color.muted }]}>{empty ?? t.common.empty}</Text>;
  return <View style={styles.list}>{items.map(render)}</View>;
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

export function KV({ label, value, strong }: { label: string; value: ReactNode; strong?: boolean }) {
  return (
    <View style={styles.kv}>
      <Text style={[type.body, { color: color.muted, flexShrink: 0 }]}>{label}</Text>
      {typeof value === 'string' || typeof value === 'number' ? (
        <Text style={[type.body, styles.num, { color: color.ink, textAlign: 'right', flexShrink: 1, fontFamily: strong ? font.bold : font.body }]}>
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
  options: { value: V; label: string }[];
  onChange: (v: V) => void;
}) {
  return (
    <View style={{ gap: space.xs }}>
      {label ? <Text style={[type.label, { color: color.text }]}>{label}</Text> : null}
      <View accessibilityRole="radiogroup" accessibilityLabel={label} style={styles.chips}>
        {options.map((o) => {
          const on = o.value === value;
          return (
            <Pressable
              key={o.value}
              accessibilityRole="radio"
              accessibilityState={{ checked: on }}
              onPress={() => onChange(o.value)}
              style={[styles.chip, on && { backgroundColor: color.brand, borderColor: color.brand }]}
            >
              <Text style={[type.label, { color: on ? '#FFFFFF' : color.text }]}>{o.label}</Text>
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

export function Check({ label, value, onChange }: { label: string; value: boolean; onChange: (v: boolean) => void }) {
  return (
    <Pressable
      accessibilityRole="checkbox"
      accessibilityState={{ checked: value }}
      onPress={() => onChange(!value)}
      style={{ flexDirection: 'row', alignItems: 'center', gap: space.sm, minHeight: touch }}
    >
      <View style={[styles.box, value && { backgroundColor: color.brand, borderColor: color.brand }]}>
        {value ? <Text style={{ color: '#fff', fontFamily: font.bold, lineHeight: 16 }}>✓</Text> : null}
      </View>
      <Text style={[type.body, { color: color.text, flexShrink: 1 }]}>{label}</Text>
    </Pressable>
  );
}

/** Bottom sheet on phones, centred dialog on wider screens. */
export function Sheet({ visible, title, onClose, children }: { visible: boolean; title: string; onClose: () => void; children: ReactNode }) {
  const { t } = useI18n();
  return (
    <Modal visible={visible} transparent animationType="fade" onRequestClose={onClose}>
      <View style={styles.backdrop}>
        <Pressable style={StyleSheet.absoluteFill} onPress={onClose} accessibilityLabel={t.common.cancel} />
        <View style={styles.sheet} accessibilityViewIsModal>
          <SafeAreaView edges={['bottom']} style={{ gap: space.md, flexShrink: 1 }}>
            <View style={styles.sectionHead}>
              <Text style={[type.heading, { color: color.ink, flexShrink: 1 }]} accessibilityRole="header">
                {title}
              </Text>
              <Button variant="ghost" label={t.common.cancel} onPress={onClose} />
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
