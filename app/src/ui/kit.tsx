import { forwardRef, useState, type ComponentRef, type ReactNode } from 'react';
import {
  ActivityIndicator,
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
import { color, radius, space, touch, type } from '../theme';
import { Icon } from './icons';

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
  return (
    <SafeAreaView style={styles.screen} edges={['top', 'left', 'right']}>
      <ScrollView contentContainerStyle={styles.screenBody} keyboardShouldPersistTaps="handled">
        {back ? (
          <Pressable
            accessibilityRole="link"
            onPress={() => (router.canGoBack() ? router.back() : router.replace(back))}
            style={{ alignSelf: 'flex-start', minHeight: 36, justifyContent: 'center', marginBottom: -space.sm }}
          >
            <Text style={[type.label, { color: color.brand }]}>‹ {t.common.back}</Text>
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
      </ScrollView>
    </SafeAreaView>
  );
}

export function Card({ children, style }: { children: ReactNode; style?: ViewStyle }) {
  return <View style={[styles.card, style]}>{children}</View>;
}

type ButtonProps = {
  label: string;
  onPress: () => void;
  variant?: 'primary' | 'secondary' | 'ghost' | 'danger';
  busy?: boolean;
  disabled?: boolean;
};

export function Button({ label, onPress, variant = 'primary', busy, disabled }: ButtonProps) {
  const off = disabled || busy;
  const v = buttonVariants[variant];
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityState={{ disabled: !!off, busy: !!busy }}
      onPress={onPress}
      disabled={off}
      style={({ pressed }) => [styles.button, v.box, pressed && { opacity: 0.85 }, off && { opacity: 0.5 }]}
    >
      {busy ? <ActivityIndicator color={v.text.color} /> : <Text style={[type.label, v.text]}>{label}</Text>}
    </Pressable>
  );
}

const buttonVariants = {
  primary: { box: { backgroundColor: color.brand }, text: { color: '#FFFFFF' } },
  secondary: { box: { backgroundColor: color.surface, borderWidth: 1, borderColor: color.border }, text: { color: color.ink } },
  ghost: { box: { backgroundColor: 'transparent' }, text: { color: color.brand } },
  danger: { box: { backgroundColor: color.danger }, text: { color: '#FFFFFF' } },
};

type FieldProps = TextInputProps & {
  label: string;
  error?: string | null;
  hint?: string;
  /** Masks the value and adds a show/hide button; pass `shown` and `onShownChange` to control it. */
  password?: boolean;
  shown?: boolean;
  onShownChange?: (shown: boolean) => void;
};

export type TextInputRef = ComponentRef<typeof TextInput>;

export const Field = forwardRef<TextInputRef, FieldProps>(function Field(
  { label, error, hint, style, password, shown, onShownChange, ...rest },
  ref,
) {
  const { t } = useI18n();
  const [ownShown, setOwnShown] = useState(false);
  const visible = shown ?? ownShown;
  const toggle = () => (onShownChange ? onShownChange(!visible) : setOwnShown(!visible));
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
        error ? { borderColor: color.danger } : null,
        style,
      ]}
      {...rest}
      secureTextEntry={password ? !visible : rest.secureTextEntry}
    />
  );
  return (
    <View style={{ gap: space.xs }}>
      <Text style={[type.label, { color: color.text }]}>{label}</Text>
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
export function Stat({ label, value, full, detail }: { label: string; value: string; full?: string; detail?: string }) {
  return (
    <Card style={{ flexGrow: 1, flexBasis: 160, gap: space.xs }}>
      <Text style={[type.label, { color: color.muted }]}>{label}</Text>
      <Text style={[type.figure, { color: color.ink }]} accessibilityLabel={full && full !== value ? full : undefined}>
        {value}
      </Text>
      {detail ? <Text style={[type.small, { color: color.muted }]}>{detail}</Text> : null}
    </Card>
  );
}

export function Centered({ children }: { children: ReactNode }) {
  return <View style={styles.centered}>{children}</View>;
}

const styles = StyleSheet.create({
  screen: { flex: 1, backgroundColor: color.canvas },
  screenBody: { padding: space.lg, gap: space.lg, maxWidth: 1400, width: '100%', alignSelf: 'center' },
  titleRow: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', justifyContent: 'space-between', gap: space.md },
  card: {
    backgroundColor: color.surface,
    borderRadius: radius.md,
    borderWidth: 1,
    borderColor: color.border,
    padding: space.lg,
  },
  button: {
    minHeight: touch,
    paddingHorizontal: space.lg,
    borderRadius: radius.md,
    alignItems: 'center',
    justifyContent: 'center',
  },
  input: {
    minHeight: touch,
    borderWidth: 1,
    borderColor: color.border,
    borderRadius: radius.md,
    paddingHorizontal: space.md,
    backgroundColor: color.surface,
    color: color.ink,
    fontSize: type.body.fontSize,
  },
  readOnly: { backgroundColor: color.canvas, color: color.muted },
  multiline: { minHeight: 96, paddingVertical: space.md, textAlignVertical: 'top' },
  passwordWrap: { position: 'relative', justifyContent: 'center' },
  passwordInput: { paddingRight: touch },
  eye: { position: 'absolute', right: 0, width: touch, height: touch, alignItems: 'center', justifyContent: 'center' },
  banner: { borderRadius: radius.md, padding: space.md },
  centered: { flex: 1, alignItems: 'center', justifyContent: 'center', padding: space.xl, backgroundColor: color.canvas },
});
