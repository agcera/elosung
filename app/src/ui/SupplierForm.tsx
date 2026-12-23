import { useState } from 'react';

import { useAction } from '../api/hooks';
import type { Supplier } from '../api/types';
import { fill, useI18n } from '../i18n';
import { ActionError, Check } from './data';
import { Button, Field, FieldRow } from './kit';

const blank = { company_name: '', contact_person: '', phone: '', email: '', tin: '', location: '', is_active: true };
type Form = typeof blank;

/** Creates a supplier, or edits the one given; shared by the supplier screen and "new supplier" on a purchase. */
export function SupplierForm({ supplier, onSaved }: { supplier?: Supplier; onSaved: (s: Supplier) => void }) {
  const { t } = useI18n();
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
  const create = useAction<object, Supplier>('POST', '/suppliers');
  const update = useAction<object, Supplier>('PATCH', `/suppliers/${supplier?.id}`);
  const action = isNew ? create : update;

  const set = <K extends keyof Form>(k: K) => (v: Form[K]) => setF((x) => ({ ...x, [k]: v }));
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
    action.mutate(body, { onSuccess: onSaved });
  };

  return (
    <>
      <FieldRow>
        <Field label={t.suppliers.company} value={f.company_name} onChangeText={set('company_name')} error={req(f.company_name)} />
        <Field label={t.suppliers.contact} value={f.contact_person} onChangeText={set('contact_person')} error={req(f.contact_person)} />
        <Field label={t.suppliers.phone} value={f.phone} onChangeText={set('phone')} keyboardType="phone-pad" error={req(f.phone)} />
        <Field label={opt(t.suppliers.email)} value={f.email} onChangeText={set('email')} keyboardType="email-address" autoCapitalize="none" />
        <Field label={opt(t.suppliers.tin)} value={f.tin} onChangeText={set('tin')} keyboardType="number-pad" />
        <Field label={opt(t.suppliers.location)} value={f.location} onChangeText={set('location')} />
      </FieldRow>
      {!isNew ? <Check label={t.common.active} value={f.is_active} onChange={set('is_active')} /> : null}
      <ActionError error={action.error} />
      <Button label={isNew ? t.common.create : t.common.save} busy={action.isPending} onPress={submit} />
    </>
  );
}
