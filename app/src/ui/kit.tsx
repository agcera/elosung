import { Children, forwardRef, isValidElement, useEffect, useState, type ComponentRef, type ReactNode } from 'react';
import {
  ActivityIndicator,
  Animated,
  Easing,
  Platform,
  Pressable,
  ScrollView,
  StyleSheet,
  Text,
  TextInput,
  View,
  type TextInputProps,
  type ViewStyle,
} from 'react-native';
import { useRouter, type Href } from 'expo-router';
import { SafeAreaView } from 'react-native-safe-area-context';

import { useI18n } from '../i18n';
import { SoftBackdrop } from '../public/Backdrop';
import { useReducedMotion } from '../public/motion';
import { color, control, elevation, font, radius, space, touch, type } from '../theme';
import { Icon, type IconName } from './icons';

export function Screen({
  children,
  title,
  actions,
  back,
}: {
  children: ReactNode;
  title?: string;
  actions?: ReactNode;
  /** Parent route, used when there is no history to go back to (deep link, reload). */
  back?: Href;
}) {
  const router = useRouter();
  const { t } = useI18n();
  const enter = useEnter();
  return (
    <SafeAreaView style={styles.screen} edges={['top', 'left', 'right']}>
      <SoftBackdrop id="screen" />
      <ScrollView contentContainerStyle={styles.screenBody} keyboardShouldPersistTaps="handled">
        <Animated.View style={[{ gap: space.lg }, enter]}>
        {back ? (
          <Pressable
            accessibilityRole="link"
            onPress={() => (router.canGoBack() ? router.back() : router.replace(back))}
            style={{ alignSelf: 'flex-start', minHeight: 36, flexDirection: 'row', alignItems: 'center', gap: 6, marginBottom: -space.sm }}
          >
            <Icon name="arrowLeft" size={16} color={color.brand} />
            <Text style={[type.label, { color: color.brand }]}>{t.common.back}</Text>
          </Pressable>
        ) : null}
        {title ? (
          <View style={styles.titleRow}>
            <Text style={[type.title, { color: color.ink }]} accessibilityRole="header">
              {title}
            </Text>
            {actions}
          </View>
        ) : null}
        {children}
        </Animated.View>
      </ScrollView>
    </SafeAreaView>
  );
}

/** Fade and short rise when a screen mounts; static under reduced motion. */
function useEnter() {
  const reduced = useReducedMotion();
  const v = useState(() => new Animated.Value(0))[0];
  useEffect(() => {
    if (reduced) {
      v.setValue(1);
      return;
    }
    Animated.timing(v, { toValue: 1, duration: 320, easing: Easing.out(Easing.cubic), useNativeDriver: Platform.OS !== 'web' }).start();
  }, [reduced, v]);
  return { opacity: v, transform: [{ translateY: v.interpolate({ inputRange: [0, 1], outputRange: [10, 0] }) }] };
}

export function Card({ children, style }: { children: ReactNode; style?: ViewStyle }) {
  return <View style={[styles.card, style]}>{children}</View>;
}

/** Fields side by side while each keeps at least `min` px; they wrap on narrower screens. */
export function FieldRow({ children, min = 200 }: { children: ReactNode; min?: number }) {
  return (
    <View style={styles.fieldRow}>
      {Children.toArray(children).map((c, i) => (
        <View key={isValidElement(c) ? c.key : i} style={{ flexGrow: 1, flexShrink: 1, flexBasis: min }}>
          {c}
        </View>
      ))}
    </View>
  );
}

type ButtonProps = {
  label: string;
  onPress: () => void;
  variant?: 'primary' | 'secondary' | 'ghost' | 'soft' | 'danger';
  busy?: boolean;
  disabled?: boolean;
  /** Shorter, for actions inside a table row or a line of a form. */
  small?: boolean;
};

export function Button({ label, onPress, variant = 'primary', busy, disabled, small }: ButtonProps) {
  const off = disabled || busy;
  const v = buttonVariants[variant];
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityState={{ disabled: !!off, busy: !!busy }}
      onPress={onPress}
      disabled={off}
      style={({ pressed }) => [styles.button, small && styles.buttonSmall, v.box, pressed && { opacity: 0.85 }, disabled && !busy && styles.buttonOff]}
    >
      {busy ? (
        <ActivityIndicator color={v.text.color} />
      ) : (
        <Text style={[type.label, { fontFamily: font.bold, fontSize: small ? 13 : 14 }, v.text, disabled && { color: color.muted }]}>{label}</Text>
      )}
    </Pressable>
  );
}

const buttonVariants = {
  primary: { box: { backgroundColor: color.brand }, text: { color: '#FFFFFF' } },
  secondary: { box: { backgroundColor: color.surface, borderWidth: 1, borderColor: color.border }, text: { color: color.ink } },
  ghost: { box: { backgroundColor: 'transparent' }, text: { color: color.brand } },
  soft: { box: { backgroundColor: color.brandTint, borderWidth: 1, borderColor: color.brandTint }, text: { color: color.brand } },
  danger: { box: { backgroundColor: color.danger }, text: { color: '#FFFFFF' } },
};

type FieldProps = TextInputProps & {
  label: string;
  error?: string | null;
  hint?: string;
  /** Keeps the label for screen readers only, when the row already shows it. */
  hideLabel?: boolean;
  /** Masks the value and adds a show/hide button; pass `shown` and `onShownChange` to control it. */
  password?: boolean;
  shown?: boolean;
  onShownChange?: (shown: boolean) => void;
};

export type TextInputRef = ComponentRef<typeof TextInput>;

export const Field = forwardRef<TextInputRef, FieldProps>(function Field(
  { label, error, hint, hideLabel, style, password, shown, onShownChange, ...rest },
  ref,
) {
  const { t } = useI18n();
  const [ownShown, setOwnShown] = useState(false);
  const visible = shown ?? ownShown;
  const toggle = () => (onShownChange ? onShownChange(!visible) : setOwnShown(!visible));
  const [focused, setFocused] = useState(false);
  const input = (
    <TextInput
      ref={ref}
      accessibilityLabel={label}
      placeholderTextColor={color.muted}
      style={[
        styles.input,
        rest.editable === false ? styles.readOnly : null,
        rest.multiline ? styles.multiline : null,
        password ? styles.passwordInput : null,
        focused ? { borderColor: color.brand, ...(Platform.OS === 'web' ? ({ boxShadow: `0 0 0 3px ${color.brandTint}`, outlineStyle: 'none' } as object) : null) } : null,
        error ? { borderColor: color.danger } : null,
        style,
      ]}
      {...rest}
      onFocus={(e) => {
        setFocused(true);
        rest.onFocus?.(e);
      }}
      onBlur={(e) => {
        setFocused(false);
        rest.onBlur?.(e);
      }}
      secureTextEntry={password ? !visible : rest.secureTextEntry}
    />
  );
  return (
    <View style={{ gap: space.xs }}>
      {hideLabel ? null : <Text style={[type.label, { color: color.text }]}>{label}</Text>}
      {password ? (
        <View style={styles.passwordWrap}>
          {input}
          <Pressable
            onPress={toggle}
            accessibilityRole="button"
            accessibilityLabel={visible ? t.auth.hidePassword : t.auth.showPassword}
            hitSlop={8}
            style={styles.eye}
          >
            <Icon name={visible ? 'eyeOff' : 'eye'} size={20} color={color.muted} />
          </Pressable>
        </View>
      ) : (
        input
      )}
      {error ? (
        <Text style={[type.small, { color: color.danger }]} accessibilityLiveRegion="polite">
          {error}
        </Text>
      ) : hint ? (
        <Text style={[type.small, { color: color.muted }]}>{hint}</Text>
      ) : null}
    </View>
  );
});

export function Banner({ tone, children }: { tone: 'info' | 'danger' | 'success' | 'warning'; children: ReactNode }) {
  const tones = {
    info: { backgroundColor: color.brandTint, color: color.brandDark },
    danger: { backgroundColor: color.dangerTint, color: color.danger },
    success: { backgroundColor: color.successTint, color: color.success },
    warning: { backgroundColor: color.warningTint, color: color.warning },
  }[tone];
  return (
    <View style={[styles.banner, { backgroundColor: tones.backgroundColor }]} accessibilityRole="alert">
      <Text style={[type.body, { color: tones.color }]}>{children}</Text>
    </View>
  );
}

/** `full` is the exact figure when `value` is shortened (1.51M); screen readers read it instead. */
export function Stat({ label, value, full, detail, icon }: { label: string; value: string; full?: string; detail?: string; icon?: IconName }) {
  return (
    <Card style={{ flexGrow: 1, flexBasis: 180, gap: space.xs }}>
      {/* Room for a two-line label, so the figures of a row line up. */}
      <View style={{ flexDirection: 'row', alignItems: 'flex-start', gap: space.sm, minHeight: 42 }}>
        {icon ? (
          <View style={styles.statIcon}>
            <Icon name={icon} size={16} color={color.brand} />
          </View>
        ) : null}
        <Text style={[type.label, { color: color.muted, flexShrink: 1, paddingTop: icon ? 6 : 0 }]}>{label}</Text>
      </View>
      <View style={{ gap: 2 }}>
        <Text style={[type.figure, { color: color.ink }]} accessibilityLabel={full && full !== value ? full : undefined}>
          {value}
        </Text>
        {detail ? <Text style={[type.small, { color: color.muted }]}>{detail}</Text> : null}
      </View>
    </Card>
  );
}

export function Centered({ children }: { children: ReactNode }) {
  return <View style={styles.centered}>{children}</View>;
}

const styles = StyleSheet.create({
  screen: { flex: 1, backgroundColor: color.canvas, overflow: 'hidden' },
  screenBody: { padding: space.lg, paddingTop: space.xl, maxWidth: 1400, width: '100%', alignSelf: 'center' },
  titleRow: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', justifyContent: 'space-between', gap: space.md },
  card: {
    backgroundColor: color.surface,
    borderRadius: radius.md,
    borderWidth: 1,
    borderColor: color.border,
    padding: space.lg,
    ...elevation,
  },
  statIcon: { width: 30, height: 30, borderRadius: 10, backgroundColor: color.brandTint, alignItems: 'center', justifyContent: 'center' },
  button: {
    minHeight: touch,
    paddingHorizontal: space.xl,
    borderRadius: 999,
    alignItems: 'center',
    justifyContent: 'center',
  },
  buttonSmall: { minHeight: 36, paddingHorizontal: space.md },
  buttonOff: { backgroundColor: color.canvas, borderWidth: 1, borderColor: color.border },
  fieldRow: { flexDirection: 'row', flexWrap: 'wrap', gap: space.md, alignItems: 'flex-start' },
  input: {
    minHeight: control,
    borderWidth: 1,
    borderColor: color.border,
    borderRadius: 14,
    paddingHorizontal: 14,
    backgroundColor: color.surface,
    color: color.ink,
    fontFamily: type.body.fontFamily,
    fontSize: type.body.fontSize,
  },
  readOnly: { backgroundColor: color.canvas, color: color.muted },
  multiline: { minHeight: 104, paddingVertical: space.md, textAlignVertical: 'top' },
  passwordWrap: { position: 'relative', justifyContent: 'center' },
  passwordInput: { paddingRight: touch },
  eye: { position: 'absolute', right: 0, width: touch, height: touch, alignItems: 'center', justifyContent: 'center' },
  banner: { borderRadius: radius.md, padding: space.md },
  centered: { flex: 1, alignItems: 'center', justifyContent: 'center', padding: space.xl, backgroundColor: color.canvas },
});
