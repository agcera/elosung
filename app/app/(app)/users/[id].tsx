import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator, Text } from 'react-native';

import type { Role } from '../../../src/api/client';
import { useAction, useApi } from '../../../src/api/hooks';
import type { User } from '../../../src/api/types';
import { dateTime } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { color, type } from '../../../src/theme';
import { ActionError, Check, ErrorRetry, KV, Section, Segmented } from '../../../src/ui/data';
import { StoreSelect } from '../../../src/ui/form';
import { Banner, Button, Field, Screen } from '../../../src/ui/kit';

/** Customers get their login from the customer screen ("Invite"), not here. */
const STAFF_ROLES: Role[] = ['ADMIN', 'STORE_MANAGER', 'MARKETER'];

export default function UserScreen() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const isNew = id === 'new';
  const { t } = useI18n();
  const user = useApi<User>(isNew ? null : `/users/${id}`);
  if (!isNew && !user.data) {
    return (
      <Screen title={t.users.title} back="/users">
        {user.isError ? <ErrorRetry error={user.error} onRetry={() => user.refetch()} /> : <ActivityIndicator color={color.brand} />}
      </Screen>
    );
  }
  return (
    <Screen title={user.data?.full_name ?? t.users.new} back="/users">
      {user.data ? <EditUser key={user.data.id} user={user.data} /> : <NewUser />}
    </Screen>
  );
}

function NewUser() {
  const { t } = useI18n();
  const router = useRouter();
  const [role, setRole] = useState<Role>('STORE_MANAGER');
  const [f, setF] = useState({ full_name: '', email: '', username: '', phone: '', store_id: '', preferred_language: 'rw' as 'en' | 'rw' });
  const [tried, setTried] = useState(false);
  const create = useAction<object, User>('POST', '/users');
  const set = <K extends keyof typeof f>(k: K) => (v: (typeof f)[K]) => setF((x) => ({ ...x, [k]: v }));
  const req = (v: string) => (tried && !v.trim() ? t.common.required : null);
  const needsStore = role === 'STORE_MANAGER';
  const submit = () => {
    setTried(true);
    if (!f.full_name.trim() || !f.email.trim() || (needsStore && !f.store_id)) return;
    create.mutate(
      {
        role,
        full_name: f.full_name.trim(),
        email: f.email.trim(),
        username: f.username.trim() || null,
        phone: f.phone.trim() || null,
        store_id: needsStore ? f.store_id : null,
        preferred_language: f.preferred_language,
      },
      { onSuccess: (u) => router.replace(`/users/${u.id}`) },
    );
  };
  return (
    <Section>
      <Segmented label={t.users.role} value={role} options={STAFF_ROLES.map((r) => ({ value: r, label: t.roles[r] }))} onChange={setRole} />
      <Field label={t.users.fullName} value={f.full_name} onChangeText={set('full_name')} error={req(f.full_name)} />
      <Field label={t.users.email} value={f.email} onChangeText={set('email')} keyboardType="email-address" autoCapitalize="none" error={req(f.email)} />
      <Field label={fill(t.common.optional, { label: t.users.username })} value={f.username} onChangeText={set('username')} autoCapitalize="none" />
      <Field label={fill(t.common.optional, { label: t.users.phone })} value={f.phone} onChangeText={set('phone')} keyboardType="phone-pad" />
      {needsStore ? (
        <>
          <StoreSelect label={t.users.store} value={f.store_id} onChange={set('store_id')} />
          <Text style={[type.small, { color: tried && !f.store_id ? color.danger : color.muted }]}>{t.users.storeHint}</Text>
        </>
      ) : null}
      <Segmented
        label={t.users.language}
        value={f.preferred_language}
        options={[
          { value: 'rw', label: 'Kinyarwanda' },
          { value: 'en', label: 'English' },
        ]}
        onChange={set('preferred_language')}
      />
      <Text style={[type.small, { color: color.muted }]}>{t.users.activationSent}</Text>
      <ActionError error={create.error} />
      <Button label={t.common.create} busy={create.isPending} onPress={submit} />
    </Section>
  );
}

function EditUser({ user: u }: { user: User }) {
  const { t } = useI18n();
  const [f, setF] = useState({ full_name: u.full_name, phone: u.phone ?? '', store_id: u.store_id ?? '', is_active: u.is_active });
  const [saved, setSaved] = useState(false);
  const update = useAction<object, User>('PATCH', `/users/${u.id}`);
  const resend = useAction<object>('POST', `/users/${u.id}/resend-activation`);
  const set = <K extends keyof typeof f>(k: K) => (v: (typeof f)[K]) => {
    setSaved(false);
    setF((x) => ({ ...x, [k]: v }));
  };
  const submit = () => {
    if (!f.full_name.trim()) return;
    update.mutate(
      {
        full_name: f.full_name.trim(),
        phone: f.phone.trim() || null,
        is_active: f.is_active,
        ...(u.role === 'STORE_MANAGER' && f.store_id ? { store_id: f.store_id } : {}),
      },
      { onSuccess: () => setSaved(true) },
    );
  };
  return (
    <>
      <Section>
        <KV label={t.users.role} value={t.roles[u.role]} />
        <KV label={t.users.email} value={u.email ?? '—'} />
        {u.username ? <KV label={t.users.username} value={u.username} /> : null}
        <KV label={t.users.lastLogin} value={u.last_login_at ? dateTime(u.last_login_at) : t.users.never} />
        {!u.login_enabled && u.is_active && u.role !== 'CUSTOMER' ? (
          <>
            <Banner tone="warning">{t.users.pending}</Banner>
            <ActionError error={resend.error} />
            {resend.isSuccess ? <Banner tone="success">{t.users.resent}</Banner> : null}
            <Button variant="secondary" label={t.users.resend} busy={resend.isPending} onPress={() => resend.mutate({})} />
          </>
        ) : null}
      </Section>
      <Section>
        <Field label={t.users.fullName} value={f.full_name} onChangeText={set('full_name')} error={!f.full_name.trim() ? t.common.required : null} />
        <Field label={fill(t.common.optional, { label: t.users.phone })} value={f.phone} onChangeText={set('phone')} keyboardType="phone-pad" />
        {u.role === 'STORE_MANAGER' ? <StoreSelect label={t.users.store} value={f.store_id} onChange={set('store_id')} /> : null}
        <Check label={t.common.active} value={f.is_active} onChange={set('is_active')} />
        <ActionError error={update.error} />
        {saved ? <Banner tone="success">{t.common.saved}</Banner> : null}
        <Button label={t.common.save} busy={update.isPending} onPress={submit} />
      </Section>
    </>
  );
}
