import { useRouter } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator, Text, View } from 'react-native';

import { qs } from '../api/client';
import { useApi, useSearchTerm } from '../api/hooks';
import type { SearchHit } from '../api/types';
import { useUser } from '../auth/AuthProvider';
import { money } from '../format';
import { useI18n } from '../i18n';
import { color, type } from '../theme';
import { ActionError, Badge, Row, SearchField } from './data';
import { Card } from './kit';

const paths: Record<SearchHit['kind'], (id: string) => `/${string}`> = {
  sale: (id) => `/sales/${id}`,
  proforma: (id) => `/proformas/${id}`,
  payment: (id) => `/payments/${id}`,
  transfer: (id) => `/transfers/${id}`,
  purchase: (id) => `/purchases/${id}`,
  expense: (id) => `/expenses?view=${id}`,
};

/** Finds an invoice, payment, transfer… by its number; the API returns only what the user may open. */
export function CodeSearch() {
  const { t } = useI18n();
  const user = useUser();
  const router = useRouter();
  const [q, setQ] = useState('');
  const term = useSearchTerm(q);
  const ready = term.length >= 2 && term.length <= 40;
  const hits = useApi<SearchHit[]>(ready ? `/search${qs({ q: term })}` : null);
  const open = (h: SearchHit) => router.push(h.kind === 'sale' && user.role === 'CUSTOMER' ? `/invoices/${h.id}` : paths[h.kind](h.id));
  return (
    <Card style={{ padding: 12, gap: 8 }}>
      <SearchField label={t.search.label} hint={t.search.hint} value={q} onChange={setQ} />
      {!ready ? null : hits.data ? (
        hits.data.length ? (
          <View>
            {hits.data.map((h) => (
              <Row
                key={`${h.kind}-${h.id}`}
                title={h.number}
                subtitle={h.detail}
                value={h.amount === null ? undefined : money(h.amount)}
                badge={<Badge label={t.search.kinds[h.kind]} tone="info" />}
                onPress={() => open(h)}
              />
            ))}
          </View>
        ) : (
          <Text style={[type.small, { color: color.muted }]}>{t.search.none}</Text>
        )
      ) : hits.isError ? (
        <ActionError error={hits.error} />
      ) : (
        <ActivityIndicator color={color.brand} />
      )}
    </Card>
  );
}
