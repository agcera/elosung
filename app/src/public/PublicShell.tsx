import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { Link, useRouter } from 'expo-router';
import Head from 'expo-router/head';
import { StatusBar } from 'expo-status-bar';
import type { ReactNode } from 'react';
import { Platform, Pressable, ScrollView, Text, View, type PressableStateCallbackType } from 'react-native';
import { SafeAreaView } from 'react-native-safe-area-context';

import { useApi } from '../api/hooks';
import type { PublicProduct, PublicSite } from '../api/types';
import { useAuth } from '../auth/AuthProvider';
import { moneyShort } from '../format';
import { useI18n, type Language } from '../i18n';
import { color, font, space, type } from '../theme';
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

const SITE_URL = 'https://elosung.rw';
const PAGE_PATHS = { home: '/', catalogue: '/catalogue', quote: '/quote' } as const;

/** Header, footer and data client for the pages visitors see without signing in. `page` is set on pages meant for search results. */
export function PublicShell({ page, children }: { page?: keyof typeof PAGE_PATHS; children: ReactNode }) {
  const { t, lang } = useI18n();
  return (
    <QueryClientProvider client={publicClient}>
      {page && Platform.OS === 'web' ? (
        <Head>
          <html lang={lang} />
          <title>{t.site.pages[page].title}</title>
          <meta name="description" content={t.site.pages[page].description} />
          <link rel="canonical" href={`${SITE_URL}${PAGE_PATHS[page]}`} />
        </Head>
      ) : null}
      <SafeAreaView style={{ flex: 1, backgroundColor: color.canvas }} edges={['top', 'left', 'right']}>
        <StatusBar style="dark" />
        <ScrollView contentContainerStyle={{ flexGrow: 1 }} keyboardShouldPersistTaps="handled" stickyHeaderIndices={[0]}>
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
      <Pressable accessibilityRole="link" style={{ minHeight: 40, justifyContent: 'center', paddingHorizontal: space.md }}>
        {(state) => {
          const { hovered } = state as PressableStateCallbackType & { hovered?: boolean };
          return <Text style={{ fontFamily: font.semibold, fontSize: 14, color: hovered ? color.brand : color.text }}>{label}</Text>;
        }}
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
    <View accessibilityRole="radiogroup" style={{ flexDirection: 'row', padding: 3, gap: 2, backgroundColor: color.brandTint, borderRadius: 999 }}>
      {opts.map((o) => (
        <Pressable
          key={o.code}
          accessibilityRole="radio"
          accessibilityLabel={o.code === 'en' ? 'English' : 'Kinyarwanda'}
          accessibilityState={{ checked: lang === o.code }}
          onPress={() => setLang(o.code)}
          style={{ paddingHorizontal: 10, minHeight: 34, justifyContent: 'center', borderRadius: 999, backgroundColor: lang === o.code ? color.surface : 'transparent' }}
        >
          <Text style={{ fontFamily: font.bold, fontSize: 12, color: lang === o.code ? color.brand : color.muted }}>{o.label}</Text>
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
    <View
      style={{
        backgroundColor: 'rgba(255,255,255,0.86)',
        borderBottomWidth: 1,
        borderBottomColor: 'rgba(13,27,22,0.08)',
        ...(Platform.OS === 'web' ? ({ backdropFilter: 'saturate(180%) blur(14px)' } as object) : null),
      }}
    >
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
          <View style={{ flex: phone ? undefined : 1, alignItems: 'flex-start' }}>
            <Link href="/" asChild>
              <Pressable accessibilityRole="link" accessibilityLabel={t.site.home}>
                <Logo size={phone ? 30 : 36} />
              </Pressable>
            </Link>
          </View>
          {phone ? null : (
            <View style={{ flexDirection: 'row', alignItems: 'center', gap: space.xs }}>
              <NavLink href="/" label={t.site.home} />
              <NavLink href="/catalogue" label={t.site.navProducts} />
              <NavLink href="/quote" label={quoteLabel} />
            </View>
          )}
          <View style={{ flex: phone ? undefined : 1, flexDirection: 'row', alignItems: 'center', justifyContent: 'flex-end', gap: space.sm }}>
            <LanguageSwitch />
            <Pressable
              accessibilityRole="button"
              onPress={() => router.push(signedIn ? '/dashboard' : '/sign-in')}
              style={({ pressed }) => ({ minHeight: 40, justifyContent: 'center', paddingHorizontal: 18, borderRadius: 999, backgroundColor: color.ink, opacity: pressed ? 0.85 : 1 })}
            >
              <Text style={{ fontFamily: font.bold, fontSize: 14, color: '#FFFFFF' }}>{signedIn ? t.nav.dashboard : t.auth.signIn}</Text>
            </Pressable>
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

function Footer() {
  const { t } = useI18n();
  const site = useSite().data;
  const phone = useLayoutKind() === 'phone';
  return (
    <View style={{ backgroundColor: color.brandDeep }}>
      <View style={{ width: '100%', maxWidth: CONTENT_WIDTH, alignSelf: 'center', paddingHorizontal: phone ? space.lg : space.xl, paddingVertical: 48, gap: 28 }}>
        <View style={{ flexDirection: phone ? 'column' : 'row', justifyContent: 'space-between', gap: 24 }}>
          <View style={{ gap: 12, maxWidth: 420 }}>
            <Logo size={30} inverse />
            {site ? (
              <Text style={{ fontFamily: font.body, fontSize: 14, lineHeight: 22, color: color.onDarkMuted }}>
                {[site.phone, site.email, site.address].filter(Boolean).join(' · ')}
              </Text>
            ) : null}
          </View>
          <View style={{ flexDirection: 'row', gap: 20, flexWrap: 'wrap' }}>
            {([['/', t.site.home], ['/catalogue', t.site.navProducts], ['/quote', t.site.navQuote]] as const).map(([href, label]) => (
              <Link key={href} href={href} style={{ fontFamily: font.semibold, fontSize: 14, color: color.onDark }}>
                {label}
              </Link>
            ))}
          </View>
        </View>
        <View style={{ height: 1, backgroundColor: 'rgba(255,255,255,0.1)' }} />
        <Text style={{ fontFamily: font.body, fontSize: 12, color: color.onDarkMuted }}>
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
    <Pressable accessible={false} style={{ flex: 1 }}>
      {(state) => {
        const { hovered } = state as PressableStateCallbackType & { hovered?: boolean };
        return (
    <View
      style={{
        flex: 1,
        backgroundColor: color.surface,
        borderRadius: 20,
        borderWidth: 1,
        borderColor: hovered ? color.brand : color.border,
        padding: space.md,
        gap: space.sm,
        transform: [{ translateY: hovered ? -4 : 0 }],
        shadowColor: color.brandDeep,
        shadowOpacity: hovered ? 0.14 : 0.04,
        shadowRadius: hovered ? 24 : 10,
        shadowOffset: { width: 0, height: hovered ? 14 : 4 },
        ...(Platform.OS === 'web' ? ({ transitionDuration: '220ms', transitionProperty: 'transform, box-shadow, border-color' } as object) : null),
      }}
    >
      <ProductPhoto productId={p.id} imageKey={p.image_key} label={name} style={{ borderRadius: 14 }} />
      <Text style={[type.small, { color: color.muted }]} numberOfLines={1}>
        {lang === 'rw' ? p.category_rw : p.category_en}
      </Text>
      <Text style={{ fontFamily: font.bold, fontSize: 15, lineHeight: 21, color: color.ink, ...(Platform.OS === 'web' ? ({ textWrap: 'pretty' } as object) : null) }} numberOfLines={2}>
        {name}
      </Text>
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
        variant={picked ? 'soft' : 'secondary'}
        label={picked ? t.site.addedToQuote : t.site.addToQuote}
        onPress={() => (picked ? quoteList.remove(p.id) : quoteList.add(p))}
      />
    </View>
        );
      }}
    </Pressable>
  );
}
