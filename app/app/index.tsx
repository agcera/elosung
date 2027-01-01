import { Redirect, useRouter } from 'expo-router';
import { ActivityIndicator, Platform, Text, View, type TextStyle } from 'react-native';
import Svg, { Path } from 'react-native-svg';

import { qs } from '../src/api/client';
import { useApi } from '../src/api/hooks';
import type { Page, PublicProduct, PublicSite } from '../src/api/types';
import { useAuth } from '../src/auth/AuthProvider';
import { useI18n } from '../src/i18n';
import { GlowBackdrop, SoftBackdrop } from '../src/public/Backdrop';
import { Float, Marquee, Reveal } from '../src/public/motion';
import { Band, CONTENT_WIDTH, ProductGrid, PublicShell, useSite } from '../src/public/PublicShell';
import { color, font, space } from '../src/theme';
import { body, Chip, ContactRow, contactRows, display, HoverCard, PillButton, SectionHead, TextLink } from '../src/public/ui';
import { EmptyState, ErrorRetry } from '../src/ui/data';
import { Icon, type IconName } from '../src/ui/icons';
import { Button } from '../src/ui/kit';
import { useLayoutKind } from '../src/ui/layout';
import { LogoMark } from '../src/ui/Logo';
import { ProductPhoto } from '../src/ui/ProductImage';

export default function Home() {
  const auth = useAuth();
  // The installed app opens on the dashboard for signed-in staff; the website always shows the homepage.
  if (Platform.OS !== 'web' && auth.status === 'signedIn') return <Redirect href="/dashboard" />;
  return (
    <PublicShell page="home">
      <HomeBody />
    </PublicShell>
  );
}


function HomeBody() {
  const kind = useLayoutKind();
  const phone = kind === 'phone';
  const site = useSite();
  const popular = useApi<Page<PublicProduct>>(`/public/products${qs({ sort: 'popular', per_page: 8 })}`);
  const featured = useApi<Page<PublicProduct>>(`/public/products${qs({ sort: 'photos', per_page: 3 })}`);
  const products = popular.data?.items ?? [];

  return (
    <>
      <Hero site={site.data} products={featured.isPending ? null : (featured.data?.items ?? [])} />
      <CategoryTicker products={products} />
      <Popular popular={popular} showPrices={!!site.data?.show_prices} />
      <Steps />
      <About site={site.data} />
      <Cta site={site} phone={phone} />
    </>
  );
}

function Hero({ site, products }: { site?: PublicSite; products: PublicProduct[] | null }) {
  const { t, lang } = useI18n();
  const router = useRouter();
  const kind = useLayoutKind();
  const phone = kind === 'phone';
  const tagline = site ? (lang === 'rw' ? site.tagline_rw : site.tagline_en) : '';
  const size = phone ? 38 : kind === 'tablet' ? 52 : 64;
  return (
    <View style={{ overflow: 'hidden' }}>
      <GlowBackdrop />
      <View
        style={{
          width: '100%',
          maxWidth: CONTENT_WIDTH,
          alignSelf: 'center',
          paddingHorizontal: phone ? space.lg : space.xl,
          paddingTop: phone ? 48 : 96,
          paddingBottom: phone ? 56 : 112,
          flexDirection: phone ? 'column' : 'row',
          alignItems: 'center',
          gap: phone ? 48 : 56,
        }}
      >
        <View style={{ flex: phone ? undefined : 1.15, alignSelf: 'stretch', justifyContent: 'center', gap: 28 }}>
          <Reveal>
            <View style={{ alignSelf: 'flex-start', flexDirection: 'row', alignItems: 'center', gap: space.sm, paddingVertical: 6, paddingHorizontal: 14, borderRadius: 999, backgroundColor: 'rgba(255,255,255,0.08)', borderWidth: 1, borderColor: 'rgba(255,255,255,0.14)' }}>
              <View style={{ width: 8, height: 8, borderRadius: 4, backgroundColor: color.logoGreen }} />
              <Text style={[body(13, font.medium), { color: color.onDark, letterSpacing: 0.4 }]}>{t.site.heroEyebrow}</Text>
            </View>
          </Reveal>
          <Reveal delay={90}>
            <Text accessibilityRole="header" style={[display(size), { color: '#FFFFFF' }, noBalance]}>
              {t.site.heroTitle}{' '}
              <Text style={{ color: color.accent }}>{t.site.heroAccent}</Text>
            </Text>
            <Swoosh width={phone ? 160 : 240} />
          </Reveal>
          {tagline ? (
            <Reveal delay={180}>
              <Text style={[body(phone ? 16 : 18), { color: color.onDarkMuted, maxWidth: 560 }]}>{tagline}</Text>
            </Reveal>
          ) : null}
          <Reveal delay={270}>
            <View style={{ flexDirection: 'row', gap: space.md, flexWrap: 'wrap' }}>
              <PillButton label={t.site.requestQuote} icon="send" onPress={() => router.push('/quote')} tone="accent" />
              <PillButton label={t.site.browseProducts} icon="arrowRight" onPress={() => router.push('/catalogue')} tone="ghost" />
            </View>
          </Reveal>
        </View>
        <View style={{ flex: phone ? undefined : 1, width: phone ? '100%' : undefined, alignItems: 'center' }}>
          <HeroCollage products={products} compact={phone} />
        </View>
      </View>
    </View>
  );
}

function Swoosh({ width }: { width: number }) {
  return (
    <Svg width={width} height={14} viewBox="0 0 240 14" style={{ marginTop: 6 }}>
      <Path d="M2 10C60 2 150 1 238 8" stroke={color.accent} strokeWidth={4} strokeLinecap="round" fill="none" opacity={0.85} />
    </Svg>
  );
}

/** Up to three products, photos first, as a tilted floating stack; empty cards while loading (null), a branded card when there are none. */
function HeroCollage({ products, compact }: { products: PublicProduct[] | null; compact: boolean }) {
  const { t, lang } = useI18n();
  const picks: (PublicProduct | null)[] = products ?? [null, null, null];
  const h = compact ? 320 : 440;
  const card = compact ? 170 : 230;
  const name = (p: PublicProduct) => (lang === 'rw' ? p.name_rw : p.name_en);
  // Front card first, so the best product is never covered.
  const spots = [
    { left: compact ? '18%' : '26%', bottom: 0, rotate: '-1deg', offset: 1800, zIndex: 3 },
    { right: '2%', top: compact ? 16 : 24, rotate: '5deg', offset: 900, zIndex: 1 },
    { left: '2%', top: compact ? 56 : 72, rotate: '-6deg', offset: 0, zIndex: 0 },
  ] as const;
  return (
    <Reveal delay={200} distance={40} style={{ width: '100%', maxWidth: 520, height: h }}>
      {picks.length ? (
        picks.map((p, i) => {
          const { rotate, offset, ...pos } = spots[i];
          return (
            <Float key={i} offset={offset} amplitude={10} style={{ position: 'absolute', ...pos, width: card }}>
              <View style={{ transform: [{ rotate }], backgroundColor: color.surface, borderRadius: 20, padding: 10, gap: 8, shadowColor: '#000', shadowOpacity: 0.3, shadowRadius: 30, shadowOffset: { width: 0, height: 18 }, elevation: 12 }}>
                {p ? (
                  <ProductPhoto productId={p.id} imageKey={p.image_key} label={name(p)} style={{ borderRadius: 14 }} />
                ) : (
                  <View style={{ aspectRatio: 1, borderRadius: 14, backgroundColor: color.brandTint }} />
                )}
                {i === 0 ? (
                  <Text numberOfLines={1} style={[body(13, font.semibold), { color: color.ink, paddingHorizontal: 4 }]}>
                    {p ? name(p) : ' '}
                  </Text>
                ) : null}
              </View>
            </Float>
          );
        })
      ) : (
        <Float style={{ position: 'absolute', left: '15%', top: 30 }}>
          <View style={{ width: card * 1.4, aspectRatio: 1, borderRadius: 28, backgroundColor: 'rgba(255,255,255,0.96)', alignItems: 'center', justifyContent: 'center', transform: [{ rotate: '-4deg' }] }}>
            <LogoMark size={card * 0.7} />
          </View>
        </Float>
      )}
      <Float offset={1200} amplitude={6} style={{ position: 'absolute', right: 0, bottom: compact ? 20 : 28, zIndex: 5 }}>
        <Chip icon="check" label={t.site.inStock} />
      </Float>
      {compact ? null : (
        <Float offset={400} amplitude={6} style={{ position: 'absolute', left: '8%', top: 0, zIndex: 5 }}>
          <Chip icon="bolt" label={t.site.highlights[1].title} accent />
        </Float>
      )}
    </Reveal>
  );
}

function CategoryTicker({ products }: { products: PublicProduct[] }) {
  const { lang } = useI18n();
  const cats = [...new Set(products.map((p) => (lang === 'rw' ? p.category_rw : p.category_en)))];
  if (cats.length < 2) return null;
  const items = cats.length < 6 ? [...cats, ...cats] : cats;
  return (
    <View style={{ backgroundColor: color.accent, paddingVertical: 14 }} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
      <Marquee>
        {items.map((c, i) => (
          <View key={`${c}-${i}`} style={{ flexDirection: 'row', alignItems: 'center', gap: 18, paddingRight: 18 }}>
            <Text style={[display(20), { color: color.ink, lineHeight: 26 }]}>{c}</Text>
            <Text style={{ color: color.brandDark, fontSize: 16 }}>✦</Text>
          </View>
        ))}
      </Marquee>
    </View>
  );
}

function Popular({ popular, showPrices }: { popular: ReturnType<typeof useApi<Page<PublicProduct>>>; showPrices: boolean }) {
  const { t } = useI18n();
  const router = useRouter();
  const phone = useLayoutKind() === 'phone';
  return (
    <Band style={{ paddingVertical: phone ? 56 : 96, gap: 36 }}>
      <Reveal>
        <View style={{ flexDirection: 'row', alignItems: 'flex-end', justifyContent: 'space-between', gap: space.lg, flexWrap: 'wrap' }}>
          <SectionHead eyebrow={t.site.navProducts} title={t.site.popularTitle} intro={t.site.popularIntro} />
          {popular.data?.items.length === 0 ? null : <TextLink label={t.site.viewAll} onPress={() => router.push('/catalogue')} />}
        </View>
      </Reveal>
      {popular.data ? (
        popular.data.items.length ? (
          <Reveal delay={120}>
            <ProductGrid products={popular.data.items} showPrices={showPrices} />
          </Reveal>
        ) : (
          <EmptyState icon="products" {...t.empty.homeProducts} action={<Button label={t.site.requestQuote} onPress={() => router.push('/quote')} />} />
        )
      ) : popular.isError ? (
        <ErrorRetry error={popular.error} onRetry={() => popular.refetch()} />
      ) : (
        <ActivityIndicator color={color.brand} />
      )}
    </Band>
  );
}

// The hero column is wide enough; balanced wrapping would squeeze it into extra lines.
const noBalance = (Platform.OS === 'web' ? { textWrap: 'wrap' } : {}) as TextStyle;

const STEP_ICONS: IconName[] = ['search', 'send', 'check'];

function Steps() {
  const { t } = useI18n();
  const phone = useLayoutKind() === 'phone';
  return (
    <View style={{ overflow: 'hidden' }}>
      <SoftBackdrop />
      <Band style={{ paddingVertical: phone ? 56 : 96, gap: 40 }}>
        <Reveal>
          <SectionHead eyebrow={t.site.stepsEyebrow} title={t.site.stepsTitle} intro={t.site.stepsIntro} />
        </Reveal>
        <View style={{ flexDirection: phone ? 'column' : 'row', gap: 20 }}>
          {t.site.steps.map((s, i) => (
            <Reveal key={s.title} delay={i * 120} style={{ flex: phone ? undefined : 1 }}>
              <HoverCard>
                <View style={{ flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between' }}>
                  <View style={{ width: 52, height: 52, borderRadius: 16, backgroundColor: color.brand, alignItems: 'center', justifyContent: 'center' }}>
                    <Icon name={STEP_ICONS[i]} size={24} color="#FFFFFF" />
                  </View>
                  <Text style={[display(44), { color: color.accent, lineHeight: 48 }]}>{String(i + 1).padStart(2, '0')}</Text>
                </View>
                <Text style={[display(22), { color: color.ink, lineHeight: 28, letterSpacing: -0.3 }]}>{s.title}</Text>
                <Text style={[body(15), { color: color.muted }]}>{s.text}</Text>
              </HoverCard>
            </Reveal>
          ))}
        </View>
      </Band>
    </View>
  );
}

const HIGHLIGHT_ICONS: IconName[] = ['store', 'bolt', 'briefcase'];

function About({ site }: { site?: PublicSite }) {
  const { t, lang } = useI18n();
  const phone = useLayoutKind() === 'phone';
  const about = site ? (lang === 'rw' ? site.about_rw : site.about_en) : '';
  return (
    <Band style={{ paddingVertical: phone ? 56 : 96, gap: 40 }}>
      <Reveal>
        <SectionHead eyebrow={t.site.aboutEyebrow} title={t.site.aboutTitle} intro={about || undefined} />
      </Reveal>
      <View style={{ flexDirection: phone ? 'column' : 'row', gap: 20 }}>
        {t.site.highlights.map((h, i) => (
          <Reveal key={h.title} delay={i * 120} style={{ flex: phone ? undefined : 1 }}>
            <HoverCard tint={i === 1 ? color.accentSoft : undefined}>
              <View style={{ width: 48, height: 48, borderRadius: 14, backgroundColor: i === 1 ? color.accent : color.brandTint, alignItems: 'center', justifyContent: 'center' }}>
                <Icon name={HIGHLIGHT_ICONS[i]} size={22} color={i === 1 ? color.ink : color.brand} />
              </View>
              <Text style={[display(20), { color: color.ink, lineHeight: 26, letterSpacing: -0.2 }]}>{h.title}</Text>
              <Text style={[body(15), { color: color.muted }]}>{h.text}</Text>
            </HoverCard>
          </Reveal>
        ))}
      </View>
    </Band>
  );
}

function Cta({ site, phone }: { site: ReturnType<typeof useSite>; phone: boolean }) {
  const { t } = useI18n();
  const router = useRouter();
  const s = site.data;
  const contacts = s ? contactRows(s) : [];
  return (
    <View style={{ paddingHorizontal: phone ? space.lg : space.xl, paddingBottom: phone ? 56 : 96 }}>
      <Reveal style={{ width: '100%', maxWidth: CONTENT_WIDTH, alignSelf: 'center' }}>
        <View style={{ borderRadius: 32, overflow: 'hidden' }}>
          <GlowBackdrop />
          <View style={{ padding: phone ? 28 : 56, flexDirection: phone ? 'column' : 'row', gap: phone ? 32 : 48, alignItems: phone ? 'stretch' : 'center' }}>
            <View style={{ flex: phone ? undefined : 1.2, gap: 24 }}>
              <SectionHead light eyebrow={t.site.contactTitle} title={t.site.ctaTitle} intro={t.site.ctaText} />
              <View style={{ flexDirection: 'row' }}>
                <PillButton label={t.site.requestQuote} icon="send" onPress={() => router.push('/quote')} tone="accent" />
              </View>
            </View>
            <View style={{ flex: phone ? undefined : 1, gap: 12 }}>
              {s ? (
                contacts.map((c) => <ContactRow key={c.icon} {...c} />)
              ) : site.isError ? (
                <ErrorRetry error={site.error} onRetry={() => site.refetch()} />
              ) : (
                <ActivityIndicator color={color.accent} />
              )}
            </View>
          </View>
        </View>
      </Reveal>
    </View>
  );
}

