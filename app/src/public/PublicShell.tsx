import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { Link, useRouter } from 'expo-router';
import { StatusBar } from 'expo-status-bar';
import type { ReactNode } from 'react';
import { Linking, Pressable, ScrollView, Text, View } from 'react-native';
import { SafeAreaView } from 'react-native-safe-area-context';

import { useApi } from '../api/hooks';
import type { PublicProduct, PublicSite } from '../api/types';
import { useAuth } from '../auth/AuthProvider';
import { moneyShort } from '../format';
import { useI18n, type Language } from '../i18n';
import { color, radius, space, type } from '../theme';
import { Badge } from '../ui/data';
import { Button } from '../ui/kit';
import { useLayoutKind } from '../ui/layout';
import { Logo } from '../ui/Logo';
import { ProductPhoto } from '../ui/ProductImage';
import { quoteList, useQuoteList } from './quoteList';

const publicClient = new QueryClient({
  defaultOptions: { queries: { staleTime: 60 * 1000, retry: 1 }, mutations: { retry: false } },
});

export const CONTENT_WIDTH = 1120;

/** Header, footer and data client for the pages visitors see without signing in. */
export function PublicShell({ children }: { children: ReactNode }) {
  return (
    <QueryClientProvider client={publicClient}>
      <SafeAreaView style={{ flex: 1, backgroundColor: color.canvas }} edges={['top', 'left', 'right']}>
        <StatusBar style="dark" />
        <ScrollView contentContainerStyle={{ flexGrow: 1 }} keyboardShouldPersistTaps="handled">
          <Header />
          <View style={{ flex: 1 }}>{children}</View>
          <Footer />
        </ScrollView>
      </SafeAreaView>
    </QueryClientProvider>
  );
}

/** Centres page content and limits its width on large screens. */
export function Band({ children, tint, style }: { children: ReactNode; tint?: string; style?: object }) {
  const phone = useLayoutKind() === 'phone';
  return (
    <View style={{ backgroundColor: tint }}>
      <View
        style={[
          { width: '100%', maxWidth: CONTENT_WIDTH, alignSelf: 'center', paddingHorizontal: phone ? space.lg : space.xl, paddingVertical: phone ? space.xl : space.xxl, gap: space.lg },
          style,
        ]}
      >
        {children}
      </View>
    </View>
  );
}

export function useSite() {
  return useApi<PublicSite>('/public/site');
}

function NavLink({ href, label }: { href: '/' | '/catalogue' | '/quote'; label: string }) {
  return (
    <Link href={href} asChild>
      <Pressable accessibilityRole="link" style={{ minHeight: 40, justifyContent: 'center', paddingHorizontal: space.sm }}>
        <Text style={[type.label, { color: color.text }]}>{label}</Text>
      </Pressable>
    </Link>
  );
}

function LanguageSwitch() {
  const { lang, setLang } = useI18n();
  const opts: { code: Language; label: string }[] = [
    { code: 'en', label: 'EN' },
    { code: 'rw', label: 'RW' },
  ];
  return (
    <View accessibilityRole="radiogroup" style={{ flexDirection: 'row', borderWidth: 1, borderColor: color.border, borderRadius: radius.md, overflow: 'hidden' }}>
      {opts.map((o) => (
        <Pressable
          key={o.code}
          accessibilityRole="radio"
          accessibilityLabel={o.code === 'en' ? 'English' : 'Kinyarwanda'}
          accessibilityState={{ checked: lang === o.code }}
          onPress={() => setLang(o.code)}
          style={{ paddingHorizontal: space.sm, minHeight: 36, justifyContent: 'center', backgroundColor: lang === o.code ? color.brandTint : color.surface }}
        >
          <Text style={[type.label, { color: lang === o.code ? color.brandDark : color.muted }]}>{o.label}</Text>
        </Pressable>
      ))}
    </View>
  );
}

function Header() {
  const { t } = useI18n();
  const auth = useAuth();
  const router = useRouter();
  const phone = useLayoutKind() === 'phone';
  const picked = useQuoteList().length;
  const signedIn = auth.status === 'signedIn';
  const quoteLabel = picked ? `${t.site.navQuote} (${picked})` : t.site.navQuote;
  return (
    <View style={{ backgroundColor: color.surface, borderBottomWidth: 1, borderBottomColor: color.border }}>
      <View
        style={{
          width: '100%',
          maxWidth: CONTENT_WIDTH,
          alignSelf: 'center',
          paddingHorizontal: phone ? space.lg : space.xl,
          paddingVertical: space.md,
          gap: space.sm,
        }}
      >
        <View style={{ flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between', gap: space.md }}>
          <Link href="/" asChild>
            <Pressable accessibilityRole="link" accessibilityLabel={t.site.home}>
              <Logo size={phone ? 30 : 36} />
            </Pressable>
          </Link>
          {phone ? null : (
            <View style={{ flexDirection: 'row', alignItems: 'center', gap: space.xs }}>
              <NavLink href="/" label={t.site.home} />
              <NavLink href="/catalogue" label={t.site.navProducts} />
              <NavLink href="/quote" label={quoteLabel} />
            </View>
          )}
          <View style={{ flexDirection: 'row', alignItems: 'center', gap: space.sm }}>
            <LanguageSwitch />
            <Button
              variant="secondary"
              label={signedIn ? t.nav.dashboard : t.auth.signIn}
              onPress={() => router.push(signedIn ? '/dashboard' : '/sign-in')}
            />
          </View>
        </View>
        {phone ? (
          <View style={{ flexDirection: 'row', gap: space.xs }}>
            <NavLink href="/" label={t.site.home} />
            <NavLink href="/catalogue" label={t.site.navProducts} />
            <NavLink href="/quote" label={quoteLabel} />
          </View>
        ) : null}
      </View>
    </View>
  );
}

export function ContactLines({ site }: { site: PublicSite }) {
  const { t } = useI18n();
  const line = (label: string, value: string, onPress?: () => void) =>
    value ? (
      <Text key={label} style={[type.body, { color: color.text }]}>
        <Text style={{ fontWeight: '600' }}>{label}: </Text>
        {onPress ? (
          <Text accessibilityRole="link" onPress={onPress} style={{ color: color.brand, textDecorationLine: 'underline' }}>
            {value}
          </Text>
        ) : (
          value
        )}
      </Text>
    ) : null;
  return (
    <View style={{ gap: space.xs }}>
      {line(t.site.phone, site.phone, () => Linking.openURL(`tel:${site.phone.replace(/\s/g, '')}`))}
      {line(t.site.email, site.email, () => Linking.openURL(`mailto:${site.email}`))}
      {line(t.site.address, site.address)}
      {line(t.site.hours, site.hours)}
    </View>
  );
}

function Footer() {
  const { t } = useI18n();
  const site = useSite().data;
  return (
    <View style={{ backgroundColor: color.brandDark }}>
      <View style={{ width: '100%', maxWidth: CONTENT_WIDTH, alignSelf: 'center', padding: space.xl, gap: space.sm }}>
        <Logo size={28} inverse />
        {site ? (
          <Text style={[type.small, { color: '#F4EFE6' }]}>
            {[site.phone, site.email, site.address].filter(Boolean).join(' · ')}
          </Text>
        ) : null}
        <Text style={[type.small, { color: '#D9CFBF' }]}>
          © {new Date().getFullYear()} E,Losung Ltd · {t.site.rights}
        </Text>
      </View>
    </View>
  );
}

/** Columns for product grids at each layout. */
export function useGridColumns(): number {
  const kind = useLayoutKind();
  return kind === 'phone' ? 2 : kind === 'tablet' ? 3 : 4;
}

export function ProductGrid({ products, showPrices }: { products: PublicProduct[]; showPrices: boolean }) {
  const columns = useGridColumns();
  const gap = space.md;
  return (
    <View style={{ flexDirection: 'row', flexWrap: 'wrap', marginHorizontal: -gap / 2 }}>
      {products.map((p) => (
        <View key={p.id} style={{ width: `${100 / columns}%`, padding: gap / 2 }}>
          <ProductCard product={p} showPrice={showPrices} />
        </View>
      ))}
    </View>
  );
}

function ProductCard({ product: p, showPrice }: { product: PublicProduct; showPrice: boolean }) {
  const { t, lang } = useI18n();
  const picked = useQuoteList().some((l) => l.product.id === p.id);
  const name = lang === 'rw' ? p.name_rw : p.name_en;
  return (
    <View
      style={{
        flex: 1,
        backgroundColor: color.surface,
        borderRadius: radius.lg,
        borderWidth: 1,
        borderColor: color.border,
        padding: space.md,
        gap: space.sm,
      }}
    >
      <ProductPhoto productId={p.id} imageKey={p.image_key} label={name} />
      <Text style={[type.small, { color: color.muted }]} numberOfLines={1}>
        {lang === 'rw' ? p.category_rw : p.category_en}
      </Text>
      <Text style={[type.body, { color: color.ink, fontWeight: '600' }]} numberOfLines={2}>
        {name}
      </Text>
      {p.brand ? (
        <Text style={[type.small, { color: color.muted }]} numberOfLines={1}>
          {p.brand}
        </Text>
      ) : null}
      <View style={{ flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between', gap: space.xs, flexWrap: 'wrap' }}>
        <Badge label={p.in_stock ? t.site.inStock : t.site.outOfStock} tone={p.in_stock ? 'success' : 'neutral'} />
        {showPrice && p.price ? (
          <Text style={[type.label, { color: color.ink }]}>
            {moneyShort(p.price)} / {p.unit}
          </Text>
        ) : null}
      </View>
      <View style={{ flex: 1 }} />
      <Button
        variant={picked ? 'ghost' : 'secondary'}
        label={picked ? t.site.addedToQuote : t.site.addToQuote}
        onPress={() => (picked ? quoteList.remove(p.id) : quoteList.add(p))}
      />
    </View>
  );
}
