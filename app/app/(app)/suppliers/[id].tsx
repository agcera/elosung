import { useLocalSearchParams, useRouter } from 'expo-router';
import { ActivityIndicator } from 'react-native';

import { useApi } from '../../../src/api/hooks';
import type { Supplier } from '../../../src/api/types';
import { useI18n } from '../../../src/i18n';
import { color } from '../../../src/theme';
import { ErrorRetry, Section } from '../../../src/ui/data';
import { Screen } from '../../../src/ui/kit';
import { SupplierForm } from '../../../src/ui/SupplierForm';

export default function SupplierScreen() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const isNew = id === 'new';
  const { t } = useI18n();
  const router = useRouter();
  const one = useApi<Supplier>(isNew ? null : `/suppliers/${id}`);
  const supplier = one.data;

  if (!isNew && !supplier) {
    return (
      <Screen title={t.suppliers.title} back="/suppliers">
        {one.isError ? <ErrorRetry error={one.error} onRetry={() => one.refetch()} /> : <ActivityIndicator color={color.brand} />}
      </Screen>
    );
  }
  return (
    <Screen title={supplier?.company_name ?? t.suppliers.new} back="/suppliers">
      <Section>
        <SupplierForm key={supplier?.id ?? 'new'} supplier={supplier} onSaved={(s) => router.dismissTo(`/suppliers?view=${s.id}`)} />
      </Section>
    </Screen>
  );
}
