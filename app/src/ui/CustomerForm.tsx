import type { Customer } from '../api/types';
import { fill, useI18n } from '../i18n';
import { Check } from './data';
import { Field, FieldRow } from './kit';

export type CustomerFields = {
  full_name: string;
  company_name: string;
  phone: string;
  tin: string;
  location: string;
  email: string;
  is_active: boolean;
};

export const blankCustomer: CustomerFields = { full_name: '', company_name: '', phone: '', tin: '', location: '', email: '', is_active: true };

export function fromCustomer(c: Customer): CustomerFields {
  return {
    full_name: c.full_name,
    company_name: c.company_name ?? '',
    phone: c.phone,
    tin: c.tin ?? '',
    location: c.location ?? '',
    email: c.email ?? '',
    is_active: c.is_active,
  };
}

export const customerValid = (f: CustomerFields) => !!f.full_name.trim() && !!f.phone.trim();

/** API body; `withActive` only when editing an existing customer. */
export function customerBody(f: CustomerFields, withActive: boolean) {
  return {
    full_name: f.full_name.trim(),
    company_name: f.company_name.trim() || null,
    phone: f.phone.trim(),
    tin: f.tin.trim() || null,
    location: f.location.trim() || null,
    email: f.email.trim() || null,
    ...(withActive ? { is_active: f.is_active } : {}),
  };
}

/** Customer fields, shared by the customer screen and "new customer" on a sale. */
export function CustomerFieldsView({
  value,
  onChange,
  tried,
  showActive,
}: {
  value: CustomerFields;
  onChange: (v: CustomerFields) => void;
  tried: boolean;
  showActive?: boolean;
}) {
  const { t } = useI18n();
  const set = <K extends keyof CustomerFields>(k: K) => (v: CustomerFields[K]) => onChange({ ...value, [k]: v });
  const req = (v: string) => (tried && !v.trim() ? t.common.required : null);
  const opt = (label: string) => fill(t.common.optional, { label });
  return (
    <>
      <FieldRow min={280}>
        <Field label={t.customers.fullName} value={value.full_name} onChangeText={set('full_name')} error={req(value.full_name)} />
        <Field label={t.customers.phone} value={value.phone} onChangeText={set('phone')} keyboardType="phone-pad" error={req(value.phone)} />
        <Field label={opt(t.customers.company)} value={value.company_name} onChangeText={set('company_name')} />
        <Field label={opt(t.customers.tin)} value={value.tin} onChangeText={set('tin')} keyboardType="number-pad" />
        <Field label={opt(t.customers.location)} value={value.location} onChangeText={set('location')} />
        <Field
          label={opt(t.customers.email)}
          hint={t.customers.emailHint}
          value={value.email}
          onChangeText={set('email')}
          keyboardType="email-address"
          autoCapitalize="none"
        />
      </FieldRow>
      {showActive ? <Check label={t.common.active} value={value.is_active} onChange={set('is_active')} /> : null}
    </>
  );
}
