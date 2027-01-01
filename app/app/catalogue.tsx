import { useRouter } from 'expo-router';
import { useEffect, useState } from 'react';
import { ActivityIndicator, Platform, Pressable, ScrollView, Text, TextInput, View, type PressableStateCallbackType } from 'react-native';

import Svg, { Defs, LinearGradient, Rect, Stop } from 'react-native-svg';

import { qs } from '../src/api/client';
import { useApi } from '../src/api/hooks';
import type { Page, PublicProduct } from '../src/api/types';
import { fill, useI18n } from '../src/i18n';
import { useSvgId } from '../src/public/Backdrop';
import { Band, ProductGrid, PublicShell, useSite } from '../src/public/PublicShell';
import { Reveal } from '../src/public/motion';
import { body, PageHero, webTransition } from '../src/public/ui';
import { color, font } from '../src/theme';
import { EmptyState, ErrorRetry, Pager, Segmented } from '../src/ui/data';
import { Icon } from '../src/ui/icons';
import { Button } from '../src/ui/kit';
import { useLayoutKind } from '../src/ui/layout';

type Sort = 'popular' | 'name' | 'newest' | 'price_asc' | 'price_desc';
const PER_PAGE = 12;

export default function Catalogue() {
  return (
    <PublicShell page="catalogue">
      <CatalogueBody />
    </PublicShell>
  );
}

function CatalogueBody() {
  const { t, lang } = useI18n();
  const router = useRouter();
  const site = useSite().data;
  const phone = useLayoutKind() === 'phone';
  const [search, setSearch] = useState('');
  const [q, setQ] = useState('');
  const [category, setCategory] = useState('');
  const [sort, setSort] = useState<Sort>('popular');
  const fadeId = useSvgId();
  const [page, setPage] = useState(1);

  useEffect(() => {
    const id = setTimeout(() => {
      setQ(search.trim());
      setPage(1);
    }, 300);
    return () => clearTimeout(id);
  }, [search]);

  const showPrices = !!site?.show_prices;
  const effectiveSort = !showPrices && sort.startsWith('price') ? 'popular' : sort;
  const list = useApi<Page<PublicProduct>>(
    `/public/products${qs({ q, category_id: category, sort: effectiveSort, page, per_page: PER_PAGE })}`,
  );
  const sorts: { value: Sort; label: string }[] = [
    { value: 'popular', label: t.site.sortPopular },
    { value: 'name', label: t.site.sortName },
    { value: 'newest', label: t.site.sortNewest },
    ...(showPrices
      ? ([
          { value: 'price_asc', label: t.site.sortPriceLow },
          { value: 'price_desc', label: t.site.sortPriceHigh },
        ] as const)
      : []),
  ];

  const cats = [{ id: '', label: t.common.all }, ...(site?.categories ?? []).map((c) => ({ id: c.id, label: lang === 'rw' ? c.name_rw : c.name_en }))];

  return (
    <>
      <PageHero title={t.site.catalogueTitle} icons={['products', 'search', 'store']}>
        <SearchBox value={search} onChange={setSearch} placeholder={t.site.searchHint} label={t.common.search} />
      </PageHero>
      <Band style={{ paddingVertical: phone ? 28 : 40, gap: 24 }}>
        {cats.length > 1 ? (
          <View>
            <ScrollView
              horizontal={phone}
              scrollEnabled={phone}
              showsHorizontalScrollIndicator={false}
              contentContainerStyle={{ gap: 8, paddingVertical: 2, flexWrap: phone ? 'nowrap' : 'wrap', flexDirection: 'row' }}
            >
              {cats.map((c) => (
                <CategoryPill
                  key={c.id || 'all'}
                  label={c.label}
                  active={category === c.id}
                  onPress={() => {
                    setCategory(c.id);
                    setPage(1);
                  }}
                />
              ))}
            </ScrollView>
            {phone ? (
              <View pointerEvents="none" style={{ position: 'absolute', right: 0, top: 0, bottom: 0, width: 48 }}>
                <Svg width="100%" height="100%" preserveAspectRatio="none" viewBox="0 0 48 10">
                  <Defs>
                    <LinearGradient id={fadeId} x1="0" y1="0" x2="1" y2="0">
                      <Stop offset="0" stopColor={color.canvas} stopOpacity="0" />
                      <Stop offset="1" stopColor={color.canvas} stopOpacity="1" />
                    </LinearGradient>
                  </Defs>
                  <Rect width="48" height="10" fill={`url(#${fadeId})`} />
                </Svg>
              </View>
            ) : null}
          </View>
        ) : null}
        <View style={{ flexDirection: phone ? 'column' : 'row', justifyContent: 'space-between', alignItems: phone ? 'flex-start' : 'center', gap: phone ? 12 : 16 }}>
          <Text style={[body(15, font.semibold), { color: color.muted }]}>{list.data ? fill(t.site.resultCount, { count: String(list.data.total) }) : ' '}</Text>
          <View style={{ flexDirection: 'row', alignItems: 'center', gap: 12, flexWrap: 'wrap' }}>
            <Text style={[body(14, font.semibold), { color: color.text }]}>{t.site.sortBy}</Text>
            <Segmented<Sort>
              value={effectiveSort}
              options={sorts}
              onChange={(v) => {
                setSort(v);
                setPage(1);
              }}
            />
          </View>
        </View>
        {list.data ? (
          <>
            {list.data.items.length ? (
              <Reveal key={`${q}|${category}|${effectiveSort}|${page}`} distance={16}>
                <ProductGrid products={list.data.items} showPrices={showPrices} />
              </Reveal>
            ) : q || category ? (
              <EmptyState
                icon="search"
                {...t.empty.catalogue}
                action={
                  <Button
                    variant="secondary"
                    label={t.site.showAll}
                    onPress={() => {
                      setSearch('');
                      setQ('');
                      setCategory('');
                      setPage(1);
                    }}
                  />
                }
              />
            ) : (
              <EmptyState icon="products" {...t.empty.homeProducts} action={<Button label={t.site.requestQuote} onPress={() => router.push('/quote')} />} />
            )}
            <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} />
          </>
        ) : list.isError ? (
          <ErrorRetry error={list.error} onRetry={() => list.refetch()} />
        ) : (
          <ActivityIndicator color={color.brand} />
        )}
      </Band>
    </>
  );
}

function SearchBox({ value, onChange, placeholder, label }: { value: string; onChange: (v: string) => void; placeholder: string; label: string }) {
  const [focused, setFocused] = useState(false);
  return (
    <View
      style={{
        maxWidth: 640,
        flexDirection: 'row',
        alignItems: 'center',
        gap: 12,
        paddingHorizontal: 20,
        minHeight: 60,
        borderRadius: 999,
        backgroundColor: color.surface,
        borderWidth: 2,
        borderColor: focused ? color.accent : 'transparent',
        shadowColor: '#000',
        shadowOpacity: 0.25,
        shadowRadius: 24,
        shadowOffset: { width: 0, height: 12 },
        ...webTransition('border-color', 160),
      }}
    >
      <Icon name="search" size={22} color={color.brand} />
      <TextInput
        accessibilityLabel={label}
        value={value}
        onChangeText={onChange}
        placeholder={placeholder}
        placeholderTextColor={color.muted}
        autoCapitalize="none"
        autoCorrect={false}
        returnKeyType="search"
        onFocus={() => setFocused(true)}
        onBlur={() => setFocused(false)}
        style={[{ flex: 1, minHeight: 56, fontFamily: font.medium, fontSize: 16, color: color.ink }, Platform.OS === 'web' ? ({ outlineStyle: 'none' } as object) : null]}
      />
    </View>
  );
}

function CategoryPill({ label, active, onPress }: { label: string; active: boolean; onPress: () => void }) {
  return (
    <Pressable accessibilityRole="button" accessibilityState={{ selected: active }} onPress={onPress}>
      {(state) => {
        const { hovered } = state as PressableStateCallbackType & { hovered?: boolean };
        return (
          <View
            style={{
              minHeight: 42,
              justifyContent: 'center',
              paddingHorizontal: 18,
              borderRadius: 999,
              backgroundColor: active ? color.brand : hovered ? color.brandTint : color.surface,
              borderWidth: 1,
              borderColor: active ? color.brand : color.border,
              ...webTransition('background-color, border-color', 160),
            }}
          >
            <Text style={{ fontFamily: font.medium, fontSize: 14, color: active ? '#FFFFFF' : color.text }}>{label}</Text>
          </View>
        );
      }}
    </Pressable>
  );
}
