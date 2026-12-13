import { Redirect, useRouter } from 'expo-router';
import { ActivityIndicator, Platform, Pressable, Text, View } from 'react-native';

import { qs } from '../src/api/client';
import { useApi } from '../src/api/hooks';
import type { Page, PublicProduct } from '../src/api/types';
import { useAuth } from '../src/auth/AuthProvider';
import { useI18n } from '../src/i18n';
import { Band, ContactLines, ProductGrid, PublicShell, useSite } from '../src/public/PublicShell';
import { color, radius, space, touch, type } from '../src/theme';
import { ErrorRetry } from '../src/ui/data';
import { Button } from '../src/ui/kit';
import { useLayoutKind } from '../src/ui/layout';

export default function Home() {
  const auth = useAuth();
  // The installed app opens on the dashboard for signed-in staff; the website always shows the homepage.
  if (Platform.OS !== 'web' && auth.status === 'signedIn') return <Redirect href="/dashboard" />;
  return (
    <PublicShell>
      <HomeBody />
    </PublicShell>
  );
}

function HomeBody() {
  const { t, lang } = useI18n();
  const router = useRouter();
  const phone = useLayoutKind() === 'phone';
  const site = useSite();
  const popular = useApi<Page<PublicProduct>>(`/public/products${qs({ sort: 'popular', per_page: 8 })}`);
  const s = site.data;
  const tagline = s ? (lang === 'rw' ? s.tagline_rw : s.tagline_en) : '';
  const about = s ? (lang === 'rw' ? s.about_rw : s.about_en) : '';

  return (
    <>
      <Band tint={color.brand} style={{ paddingVertical: phone ? space.xxl : 72 }}>
        <Text style={{ fontSize: phone ? 30 : 44, lineHeight: phone ? 36 : 52, fontWeight: '800', color: '#FFFFFF', maxWidth: 720 }} accessibilityRole="header">
          {t.site.heroTitle}
        </Text>
        {tagline ? <Text style={[type.body, { fontSize: 17, lineHeight: 26, color: '#F4EFE6', maxWidth: 640 }]}>{tagline}</Text> : null}
        <View style={{ flexDirection: 'row', gap: space.md, flexWrap: 'wrap' }}>
          <HeroButton label={t.site.requestQuote} onPress={() => router.push('/quote')} solid />
          <HeroButton label={t.site.browseProducts} onPress={() => router.push('/catalogue')} />
        </View>
      </Band>

      <Band>
        <View style={{ flexDirection: 'row', alignItems: 'flex-end', justifyContent: 'space-between', gap: space.md, flexWrap: 'wrap' }}>
          <View style={{ gap: space.xs }}>
            <Text style={[type.title, { color: color.ink }]} accessibilityRole="header">
              {t.site.popularTitle}
            </Text>
            <Text style={[type.body, { color: color.muted }]}>{t.site.popularIntro}</Text>
          </View>
          <Button variant="secondary" label={t.site.viewAll} onPress={() => router.push('/catalogue')} />
        </View>
        {popular.data ? (
          popular.data.items.length ? (
            <ProductGrid products={popular.data.items} showPrices={!!s?.show_prices} />
          ) : (
            <Text style={[type.body, { color: color.muted }]}>{t.site.noProducts}</Text>
          )
        ) : popular.isError ? (
          <ErrorRetry error={popular.error} onRetry={() => popular.refetch()} />
        ) : (
          <ActivityIndicator color={color.brand} />
        )}
      </Band>

      <Band tint={color.surface}>
        <View style={{ flexDirection: phone ? 'column' : 'row', gap: space.xl }}>
          <View style={{ flex: phone ? undefined : 3, gap: space.md }}>
            <Text style={[type.title, { color: color.ink }]} accessibilityRole="header">
              {t.site.aboutTitle}
            </Text>
            {about ? <Text style={[type.body, { color: color.text, lineHeight: 24 }]}>{about}</Text> : null}
            <View style={{ flexDirection: phone ? 'column' : 'row', gap: space.md, marginTop: space.sm }}>
              {t.site.highlights.map((h) => (
                <View key={h.title} style={{ flex: phone ? undefined : 1, gap: space.xs, padding: space.lg, borderRadius: radius.lg, backgroundColor: color.brandTint }}>
                  <Text style={[type.heading, { color: color.brandDark }]}>{h.title}</Text>
                  <Text style={[type.small, { color: color.text, lineHeight: 18 }]}>{h.text}</Text>
                </View>
              ))}
            </View>
          </View>
          <View style={{ flex: phone ? undefined : 2, alignSelf: phone ? 'stretch' : 'flex-start', gap: space.md, padding: space.lg, borderRadius: radius.lg, borderWidth: 1, borderColor: color.border }}>
            <Text style={[type.heading, { color: color.ink }]} accessibilityRole="header">
              {t.site.contactTitle}
            </Text>
            {s ? <ContactLines site={s} /> : site.isError ? <ErrorRetry error={site.error} onRetry={() => site.refetch()} /> : <ActivityIndicator color={color.brand} />}
            <Button label={t.site.requestQuote} onPress={() => router.push('/quote')} />
          </View>
        </View>
      </Band>
    </>
  );
}

function HeroButton({ label, onPress, solid }: { label: string; onPress: () => void; solid?: boolean }) {
  return (
    <Pressable
      accessibilityRole="button"
      onPress={onPress}
      style={({ pressed }) => ({
        minHeight: touch,
        justifyContent: 'center',
        paddingHorizontal: space.xl,
        borderRadius: radius.md,
        borderWidth: 1,
        borderColor: solid ? color.surface : '#F4EFE6',
        backgroundColor: solid ? color.surface : 'transparent',
        opacity: pressed ? 0.85 : 1,
      })}
    >
      <Text style={[type.label, { fontSize: 15, color: solid ? color.brandDark : '#FFFFFF' }]}>{label}</Text>
    </Pressable>
  );
}
