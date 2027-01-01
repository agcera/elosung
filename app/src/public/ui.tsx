import type { ReactNode } from 'react';
import { Linking, Platform, Pressable, Text, View, type PressableStateCallbackType, type TextStyle } from 'react-native';

import { color, font, space, touch } from '../theme';
import { Icon, type IconName } from '../ui/icons';
import { useLayoutKind } from '../ui/layout';
import { GlowBackdrop } from './Backdrop';
import { Float, Reveal } from './motion';
import { CONTENT_WIDTH } from './PublicShell';

// Balanced wrapping on web keeps a lone last word off its own line.
const balance = (Platform.OS === 'web' ? { textWrap: 'balance' } : {}) as TextStyle;
export const display = (size: number): TextStyle => ({ fontFamily: font.displayHeavy, fontSize: size, lineHeight: Math.round(size * 1.08), letterSpacing: -size * 0.025, ...balance });
export const body = (size = 16, family: string = font.body): TextStyle => ({ fontFamily: family, fontSize: size, lineHeight: Math.round(size * 1.6) });

export const webTransition = (props: string, ms = 200): object =>
  Platform.OS === 'web' ? { transitionDuration: `${ms}ms`, transitionProperty: props } : {};

type Hoverable = PressableStateCallbackType & { hovered?: boolean };

export function PillButton({
  label,
  icon,
  onPress,
  tone,
  busy,
  disabled,
}: {
  label: string;
  icon?: IconName;
  onPress: () => void;
  tone: 'accent' | 'ghost' | 'dark' | 'brand';
  busy?: boolean;
  disabled?: boolean;
}) {
  const bg = { accent: color.accent, dark: color.ink, brand: color.brand, ghost: 'rgba(255,255,255,0.06)' }[tone];
  const fg = tone === 'accent' ? color.ink : '#FFFFFF';
  const off = disabled || busy;
  return (
    <Pressable accessibilityRole="button" accessibilityState={{ disabled: !!off, busy: !!busy }} disabled={off} onPress={onPress}>
      {(state) => {
        const { pressed, hovered } = state as Hoverable;
        const lift = hovered && !pressed && !off;
        return (
          <View
            style={{
              minHeight: touch + 4,
              flexDirection: 'row',
              alignItems: 'center',
              justifyContent: 'center',
              gap: 10,
              paddingHorizontal: 26,
              borderRadius: 999,
              backgroundColor: bg,
              borderWidth: tone === 'ghost' ? 1 : 0,
              borderColor: 'rgba(255,255,255,0.28)',
              opacity: off ? 0.55 : pressed ? 0.85 : 1,
              transform: [{ translateY: lift ? -2 : 0 }],
              shadowColor: tone === 'accent' ? color.accent : tone === 'brand' ? color.brand : '#000',
              shadowOpacity: lift ? 0.45 : tone === 'ghost' ? 0 : 0.22,
              shadowRadius: 20,
              shadowOffset: { width: 0, height: 8 },
              ...webTransition('transform, box-shadow, opacity', 180),
            }}
          >
            <Text style={[body(15, font.bold), { color: fg }]}>{busy ? '…' : label}</Text>
            {icon ? (
              <View style={{ transform: [{ translateX: lift ? 3 : 0 }], ...webTransition('transform', 180) }}>
                <Icon name={icon} size={18} color={fg} />
              </View>
            ) : null}
          </View>
        );
      }}
    </Pressable>
  );
}

export function SectionHead({ eyebrow, title, intro, light, size }: { eyebrow?: string; title: string; intro?: string; light?: boolean; size?: number }) {
  const phone = useLayoutKind() === 'phone';
  return (
    <View style={{ gap: 10, maxWidth: 680 }}>
      {eyebrow ? <Text style={[body(13, font.semibold), { color: light ? color.accent : color.brand, letterSpacing: 1.4, textTransform: 'uppercase' }]}>{eyebrow}</Text> : null}
      <Text accessibilityRole="header" style={[display(size ?? (phone ? 30 : 40)), { color: light ? '#FFFFFF' : color.ink }]}>
        {title}
      </Text>
      {intro ? <Text style={[body(phone ? 15 : 17), { color: light ? color.onDarkMuted : color.muted }]}>{intro}</Text> : null}
    </View>
  );
}

/** Dark glowing band that opens inner public pages; on wide screens a cluster of floating icon tiles fills the right side. */
export function PageHero({ eyebrow, title, intro, icons, fill, children }: { eyebrow?: string; title: string; intro?: string; icons?: [IconName, IconName, IconName]; /** Takes the whole height left on the page. */ fill?: boolean; children?: ReactNode }) {
  const phone = useLayoutKind() === 'phone';
  return (
    <View style={[{ overflow: 'hidden' }, fill && { flex: 1, justifyContent: 'center' }]}>
      <GlowBackdrop />
      <View style={{ width: '100%', maxWidth: CONTENT_WIDTH, alignSelf: 'center', paddingHorizontal: phone ? space.lg : space.xl, paddingTop: phone ? 40 : 72, paddingBottom: phone ? 40 : 64, flexDirection: 'row', alignItems: 'center', gap: 48 }}>
        <View style={{ flex: 1, gap: 28 }}>
          <Reveal>
            <SectionHead light eyebrow={eyebrow} title={title} intro={intro} size={phone ? 34 : 52} />
          </Reveal>
          {children ? <Reveal delay={120}>{children}</Reveal> : null}
        </View>
        {icons && !phone ? <IconTiles icons={icons} /> : null}
      </View>
    </View>
  );
}

function IconTiles({ icons }: { icons: [IconName, IconName, IconName] }) {
  const tiles = [
    { left: 0, top: 30, size: 96, bg: color.surface, fg: color.brand, rotate: '-8deg', offset: 0 },
    { left: 124, top: 0, size: 112, bg: color.accent, fg: color.ink, rotate: '6deg', offset: 700 },
    { left: 76, top: 150, size: 80, bg: 'rgba(255,255,255,0.12)', fg: '#FFFFFF', rotate: '-3deg', offset: 1400 },
  ] as const;
  return (
    <Reveal delay={200} distance={32} style={{ width: 250, height: 240 }}>
      {tiles.map((t, i) => (
        <Float key={i} offset={t.offset} amplitude={8} style={{ position: 'absolute', left: t.left, top: t.top }}>
          <View
            style={{
              width: t.size,
              height: t.size,
              borderRadius: t.size * 0.28,
              backgroundColor: t.bg,
              alignItems: 'center',
              justifyContent: 'center',
              transform: [{ rotate: t.rotate }],
              borderWidth: i === 2 ? 1 : 0,
              borderColor: 'rgba(255,255,255,0.2)',
              shadowColor: '#000',
              shadowOpacity: 0.3,
              shadowRadius: 24,
              shadowOffset: { width: 0, height: 14 },
            }}
          >
            <Icon name={icons[i]} size={t.size * 0.38} color={t.fg} />
          </View>
        </Float>
      ))}
    </Reveal>
  );
}

/** White card that lifts on hover (web). */
export function HoverCard({ children, tint, padding = 26 }: { children: ReactNode; tint?: string; padding?: number }) {
  return (
    <Pressable accessible={false} style={{ flex: 1 }}>
      {(state) => {
        const { hovered } = state as Hoverable;
        return (
          <View
            style={{
              flex: 1,
              gap: 14,
              padding,
              borderRadius: 24,
              backgroundColor: tint ?? color.surface,
              borderWidth: 1,
              borderColor: hovered ? color.brand : color.border,
              transform: [{ translateY: hovered ? -4 : 0 }],
              shadowColor: color.brandDeep,
              shadowOpacity: hovered ? 0.14 : 0.05,
              shadowRadius: hovered ? 28 : 12,
              shadowOffset: { width: 0, height: hovered ? 16 : 6 },
              ...webTransition('transform, box-shadow, border-color', 220),
            }}
          >
            {children}
          </View>
        );
      }}
    </Pressable>
  );
}

/** Plain white panel with the public site's rounding and soft shadow. */
export function Panel({ children, style }: { children: ReactNode; style?: object }) {
  return (
    <View
      style={[
        { gap: 16, padding: 24, borderRadius: 24, backgroundColor: color.surface, borderWidth: 1, borderColor: color.border, shadowColor: color.brandDeep, shadowOpacity: 0.06, shadowRadius: 18, shadowOffset: { width: 0, height: 8 } },
        style,
      ]}
    >
      {children}
    </View>
  );
}

export function TextLink({ label, onPress }: { label: string; onPress: () => void }) {
  return (
    <Pressable accessibilityRole="link" onPress={onPress} style={{ minHeight: touch, justifyContent: 'center' }}>
      {(state) => {
        const { hovered } = state as Hoverable;
        return (
          <View style={{ flexDirection: 'row', alignItems: 'center', gap: 8, borderBottomWidth: 2, borderBottomColor: hovered ? color.brand : color.accent, paddingBottom: 2 }}>
            <Text style={[body(15, font.bold), { color: color.brand }]}>{label}</Text>
            <Icon name="arrowRight" size={16} color={color.brand} />
          </View>
        );
      }}
    </Pressable>
  );
}

export function Chip({ icon, label, accent }: { icon: IconName; label: string; accent?: boolean }) {
  return (
    <View style={{ flexDirection: 'row', alignItems: 'center', gap: 8, paddingVertical: 10, paddingHorizontal: 14, borderRadius: 999, backgroundColor: accent ? color.accent : color.surface, shadowColor: '#000', shadowOpacity: 0.25, shadowRadius: 18, shadowOffset: { width: 0, height: 10 }, elevation: 8 }}>
      <View style={{ width: 26, height: 26, borderRadius: 13, alignItems: 'center', justifyContent: 'center', backgroundColor: accent ? 'rgba(13,27,22,0.12)' : color.brandTint }}>
        <Icon name={icon} size={15} color={accent ? color.ink : color.brand} />
      </View>
      <Text style={[body(13, font.semibold), { color: color.ink }]}>{label}</Text>
    </View>
  );
}

/** Contact line on a dark surface; phone and email open the dialer or mail app. */
export function ContactRow({ icon, value, href }: { icon: IconName; value: string; href?: string }) {
  const inner = (
    <View style={{ flexDirection: 'row', alignItems: 'center', gap: 14, padding: 14, borderRadius: 18, backgroundColor: 'rgba(255,255,255,0.07)', borderWidth: 1, borderColor: 'rgba(255,255,255,0.12)' }}>
      <View style={{ width: 40, height: 40, borderRadius: 12, backgroundColor: 'rgba(242,177,58,0.16)', alignItems: 'center', justifyContent: 'center' }}>
        <Icon name={icon} size={19} color={color.accent} />
      </View>
      <Text style={[body(15, font.medium), { color: color.onDark, flex: 1 }]}>{value}</Text>
    </View>
  );
  return href ? (
    <Pressable accessibilityRole="link" onPress={() => Linking.openURL(href)}>
      {inner}
    </Pressable>
  ) : (
    inner
  );
}

export function contactRows(s: { phone: string; email: string; address: string; hours: string }): { icon: IconName; value: string; href?: string }[] {
  return [
    { icon: 'phone' as const, value: s.phone, href: `tel:${s.phone.replace(/\s/g, '')}` },
    { icon: 'mail' as const, value: s.email, href: `mailto:${s.email}` },
    { icon: 'pin' as const, value: s.address },
    { icon: 'clock' as const, value: s.hours },
  ].filter((c) => c.value);
}
