import { useEffect, useState } from 'react';
import { ActivityIndicator, Text, View } from 'react-native';

import { qs } from '../src/api/client';
import { useApi } from '../src/api/hooks';
import type { Page, PublicProduct } from '../src/api/types';
import { fill, useI18n } from '../src/i18n';
import { Band, ProductGrid, PublicShell, useSite } from '../src/public/PublicShell';
import { color, space, type } from '../src/theme';
import { ErrorRetry, Pager, Segmented } from '../src/ui/data';
import { SelectField } from '../src/ui/form';
import { Field } from '../src/ui/kit';

type Sort = 'popular' | 'name' | 'newest' | 'price_asc' | 'price_desc';
const PER_PAGE = 12;

export default function Catalogue() {
  return (
    <PublicShell>
      <CatalogueBody />
    </PublicShell>
  );
}

function CatalogueBody() {
  const { t, lang } = useI18n();
  const site = useSite().data;
  const [search, setSearch] = useState('');
  const [q, setQ] = useState('');
  const [category, setCategory] = useState('');
  const [sort, setSort] = useState<Sort>('popular');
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

  return (
    <Band>
      <Text style={[type.title, { color: color.ink }]} accessibilityRole="header">
        {t.site.catalogueTitle}
      </Text>
      <View style={{ gap: space.md }}>
        <Field label={t.common.search} value={search} onChangeText={setSearch} placeholder={t.site.searchHint} autoCapitalize="none" />
        {site?.categories.length ? (
          <SelectField<string>
            label={t.products.category}
            value={category}
            options={[{ value: '', label: t.common.all }, ...site.categories.map((c) => ({ value: c.id, label: lang === 'rw' ? c.name_rw : c.name_en }))]}
            onChange={(v) => {
              setCategory(v);
              setPage(1);
            }}
          />
        ) : null}
        <Segmented<Sort>
          label={t.site.sortBy}
          value={effectiveSort}
          options={sorts}
          onChange={(v) => {
            setSort(v);
            setPage(1);
          }}
        />
      </View>
      {list.data ? (
        <>
          <Text style={[type.small, { color: color.muted }]}>{fill(t.site.resultCount, { count: String(list.data.total) })}</Text>
          {list.data.items.length ? (
            <ProductGrid products={list.data.items} showPrices={showPrices} />
          ) : (
            <Text style={[type.body, { color: color.muted }]}>{t.site.noResults}</Text>
          )}
          <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} />
        </>
      ) : list.isError ? (
        <ErrorRetry error={list.error} onRetry={() => list.refetch()} />
      ) : (
        <ActivityIndicator color={color.brand} />
      )}
    </Band>
  );
}
