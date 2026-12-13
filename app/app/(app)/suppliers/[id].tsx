import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator } from 'react-native';

import { useAction, useApi } from '../../../src/api/hooks';
import type { Supplier } from '../../../src/api/types';
import { fill, useI18n } from '../../../src/i18n';
import { color } from '../../../src/theme';
import { ActionError, Check, ErrorRetry, Section } from '../../../src/ui/data';
import { Banner, Button, Field, Screen } from '../../../src/ui/kit';

const blank = { company_name: '', contact_person: '', phone: '', email: '', tin: '', location: '', is_active: true };
type Form = typeof blank;

export default function SupplierScreen() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const isNew = id === 'new';
  const { t } = useI18n();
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
      <SupplierForm key={supplier?.id ?? 'new'} supplier={supplier} />
    </Screen>
  );
}

function SupplierForm({ supplier }: { supplier?: Supplier }) {
  const { t } = useI18n();
  const router = useRouter();
  const isNew = !supplier;
  const [f, setF] = useState<Form>(() =>
    supplier
      ? {
          company_name: supplier.company_name,
          contact_person: supplier.contact_person,
          phone: supplier.phone,
          email: supplier.email ?? '',
          tin: supplier.tin ?? '',
          location: supplier.location ?? '',
          is_active: supplier.is_active,
        }
      : blank,
  );
  const [tried, setTried] = useState(false);
  const [saved, setSaved] = useState(false);
  const create = useAction<object, Supplier>('POST', '/suppliers');
  const update = useAction<object, Supplier>('PATCH', `/suppliers/${supplier?.id}`);
  const action = isNew ? create : update;

  const set = <K extends keyof Form>(k: K) => (v: Form[K]) => {
    setSaved(false);
    setF((x) => ({ ...x, [k]: v }));
  };
  const req = (v: string) => (tried && !v.trim() ? t.common.required : null);
  const opt = (label: string) => fill(t.common.optional, { label });

  const submit = () => {
    setTried(true);
    if (!f.company_name.trim() || !f.contact_person.trim() || !f.phone.trim()) return;
    const body = {
      company_name: f.company_name.trim(),
      contact_person: f.contact_person.trim(),
      phone: f.phone.trim(),
      email: f.email.trim() || null,
      tin: f.tin.trim() || null,
      location: f.location.trim() || null,
      ...(isNew ? {} : { is_active: f.is_active }),
    };
    action.mutate(body, {
      onSuccess: (s) => (isNew ? router.replace(`/suppliers/${s.id}`) : setSaved(true)),
    });
  };

  return (
    <Section>
        <Field label={t.suppliers.company} value={f.company_name} onChangeText={set('company_name')} error={req(f.company_name)} />
        <Field label={t.suppliers.contact} value={f.contact_person} onChangeText={set('contact_person')} error={req(f.contact_person)} />
        <Field label={t.suppliers.phone} value={f.phone} onChangeText={set('phone')} keyboardType="phone-pad" error={req(f.phone)} />
        <Field label={opt(t.suppliers.email)} value={f.email} onChangeText={set('email')} keyboardType="email-address" autoCapitalize="none" />
        <Field label={opt(t.suppliers.tin)} value={f.tin} onChangeText={set('tin')} keyboardType="number-pad" />
        <Field label={opt(t.suppliers.location)} value={f.location} onChangeText={set('location')} />
        {!isNew ? <Check label={t.common.active} value={f.is_active} onChange={set('is_active')} /> : null}
        <ActionError error={action.error} />
        {saved ? <Banner tone="success">{t.common.saved}</Banner> : null}
        <Button label={isNew ? t.common.create : t.common.save} busy={action.isPending} onPress={submit} />
      </Section>
  );
}
