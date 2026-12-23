import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator } from 'react-native';

import { useAction, useApi } from '../../../src/api/hooks';
import type { Customer } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { useI18n } from '../../../src/i18n';
import { color } from '../../../src/theme';
import { blankCustomer, customerBody, CustomerFieldsView, customerValid, fromCustomer, type CustomerFields } from '../../../src/ui/CustomerForm';
import { ActionError, ErrorRetry, Section } from '../../../src/ui/data';
import { Banner, Button, Screen } from '../../../src/ui/kit';

/** Create or edit form; the details are read in the dialog on the list. */
export default function CustomerScreen() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const isNew = id === 'new';
  const { t } = useI18n();
  const user = useUser();
  const customer = useApi<Customer>(isNew ? null : `/customers/${id}`);
  const c = customer.data;

  if (user.role === 'MARKETER') {
    return (
      <Screen title={t.customers.title} back="/customers">
        <Banner tone="danger">{t.errors.forbidden}</Banner>
      </Screen>
    );
  }
  if (!isNew && !c) {
    return (
      <Screen title={t.customers.title} back="/customers">
        {customer.isError ? <ErrorRetry error={customer.error} onRetry={() => customer.refetch()} /> : <ActivityIndicator color={color.brand} />}
      </Screen>
    );
  }
  return (
    <Screen title={c?.company_name || c?.full_name || t.customers.new} back="/customers">
      <CustomerEditor key={c?.id ?? 'new'} customer={c} />
    </Screen>
  );
}

function CustomerEditor({ customer: c }: { customer?: Customer }) {
  const { t } = useI18n();
  const router = useRouter();
  const isNew = !c;
  const [f, setF] = useState<CustomerFields>(() => (c ? fromCustomer(c) : blankCustomer));
  const [tried, setTried] = useState(false);
  const create = useAction<object, Customer>('POST', '/customers');
  const update = useAction<object, Customer>('PATCH', `/customers/${c?.id}`);
  const action = isNew ? create : update;

  const submit = () => {
    setTried(true);
    if (!customerValid(f)) return;
    action.mutate(customerBody(f, !isNew), { onSuccess: (x) => router.dismissTo(`/customers?view=${x.id}`) });
  };

  return (
    <Section>
      <CustomerFieldsView value={f} onChange={setF} tried={tried} showActive={!isNew} />
      <ActionError error={action.error} />
      <Button label={isNew ? t.common.create : t.common.save} busy={action.isPending} onPress={submit} />
    </Section>
  );
}
