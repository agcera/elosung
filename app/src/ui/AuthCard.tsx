import { StatusBar } from 'expo-status-bar';
import type { ReactNode } from 'react';
import { Link } from 'expo-router';
import { KeyboardAvoidingView, Platform, Pressable, ScrollView, Text, View } from 'react-native';
import { SafeAreaView } from 'react-native-safe-area-context';

import { useI18n } from '../i18n';
import { GlowBackdrop, SoftBackdrop } from '../public/Backdrop';
import { Reveal } from '../public/motion';
import { body, display } from '../public/ui';
import { color, font, space } from '../theme';
import { Icon, type IconName } from './icons';
import { useLayoutKind } from './layout';
import { Logo } from './Logo';

const HIGHLIGHT_ICONS: IconName[] = ['store', 'bolt', 'briefcase'];

/** Sign-in, activation and password reset: brand panel beside the form on wide screens, stacked on phones. */
export function AuthCard({ title, intro, children }: { title: string; intro?: string; children: ReactNode }) {
  const { t } = useI18n();
  const phone = useLayoutKind() === 'phone';

  const form = (
    <Reveal delay={phone ? 120 : 80} style={{ width: '100%', maxWidth: 440, alignSelf: 'center' }}>
      <View
        style={{
          gap: space.lg,
          padding: phone ? 24 : 36,
          borderRadius: 28,
          backgroundColor: color.surface,
          borderWidth: 1,
          borderColor: color.border,
          shadowColor: color.brandDeep,
          shadowOpacity: 0.16,
          shadowRadius: 40,
          shadowOffset: { width: 0, height: 20 },
          elevation: 10,
        }}
      >
        <View style={{ gap: 8 }}>
          <Text style={[display(phone ? 28 : 34), { color: color.ink }]} accessibilityRole="header">
            {title}
          </Text>
          {intro ? <Text style={[body(15), { color: color.muted }]}>{intro}</Text> : null}
        </View>
        {children}
      </View>
    </Reveal>
  );

  const logo = (
    <Link href="/" asChild>
      <Pressable accessibilityRole="link" accessibilityLabel={t.site.home} style={{ alignSelf: phone ? 'center' : 'flex-start' }}>
        <Logo size={phone ? 38 : 42} inverse />
      </Pressable>
    </Link>
  );

  return (
    <SafeAreaView style={{ flex: 1, backgroundColor: color.brandDeep }}>
      <StatusBar style="light" />
      <KeyboardAvoidingView style={{ flex: 1 }} behavior={Platform.OS === 'ios' ? 'padding' : undefined}>
        {phone ? (
          <View style={{ flex: 1 }}>
            <GlowBackdrop id="auth" />
            <ScrollView contentContainerStyle={{ flexGrow: 1, justifyContent: 'center', padding: space.lg, gap: 28 }} keyboardShouldPersistTaps="handled">
              <Reveal>{logo}</Reveal>
              {form}
            </ScrollView>
          </View>
        ) : (
          <View style={{ flex: 1, flexDirection: 'row' }}>
            <View style={{ flex: 1, overflow: 'hidden' }}>
              <GlowBackdrop id="auth" />
              <View style={{ flex: 1, padding: 56, justifyContent: 'space-between', gap: 40 }}>
                <Reveal>{logo}</Reveal>
                <View style={{ gap: 32, maxWidth: 520 }}>
                  <Reveal delay={100}>
                    <Text style={[display(44), { color: '#FFFFFF' }]}>
                      {t.site.heroTitle} <Text style={{ color: color.accent }}>{t.site.heroAccent}</Text>
                    </Text>
                  </Reveal>
                  <View style={{ gap: 18 }}>
                    {t.site.highlights.map((h, i) => (
                      <Reveal key={h.title} delay={200 + i * 100}>
                        <View style={{ flexDirection: 'row', gap: 16, alignItems: 'flex-start' }}>
                          <View style={{ width: 42, height: 42, borderRadius: 13, backgroundColor: 'rgba(242,177,58,0.16)', alignItems: 'center', justifyContent: 'center' }}>
                            <Icon name={HIGHLIGHT_ICONS[i]} size={20} color={color.accent} />
                          </View>
                          <View style={{ flex: 1, gap: 2 }}>
                            <Text style={{ fontFamily: font.bold, fontSize: 16, color: '#FFFFFF' }}>{h.title}</Text>
                            <Text style={[body(14), { color: color.onDarkMuted }]}>{h.text}</Text>
                          </View>
                        </View>
                      </Reveal>
                    ))}
                  </View>
                </View>
                <View />
              </View>
            </View>
            <View style={{ flex: 1, overflow: 'hidden' }}>
              <SoftBackdrop id="auth-form" />
              <ScrollView contentContainerStyle={{ flexGrow: 1, justifyContent: 'center', padding: 40 }} keyboardShouldPersistTaps="handled">
                {form}
              </ScrollView>
            </View>
          </View>
        )}
      </KeyboardAvoidingView>
    </SafeAreaView>
  );
}

/** Back link under auth forms: arrow plus muted label. */
export function AuthBackLink({ href, label }: { href: '/' | '/sign-in'; label: string }) {
  return (
    <Link href={href} asChild>
      <Pressable accessibilityRole="link" style={{ flexDirection: 'row', alignItems: 'center', justifyContent: 'center', gap: 6, minHeight: 32 }}>
        <Icon name="arrowLeft" size={16} color={color.muted} />
        <Text style={{ fontFamily: font.semibold, fontSize: 14, color: color.muted }}>{label}</Text>
      </Pressable>
    </Link>
  );
}
