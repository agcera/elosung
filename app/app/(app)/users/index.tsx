import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs, type Role } from '../../../src/api/client';
import { useList, useSearchTerm } from '../../../src/api/hooks';
import type { User } from '../../../src/api/types';
import { dateTime } from '../../../src/format';
import { useI18n } from '../../../src/i18n';
import { Badge, ListBody, Pager, Row, Segmented } from '../../../src/ui/data';
import { Button, Field, Screen } from '../../../src/ui/kit';

const ROLES: Role[] = ['ADMIN', 'STORE_MANAGER', 'MARKETER'];

export default function UsersScreen() {
  const { t } = useI18n();
  const router = useRouter();
  const [q, setQ] = useState('');
  const search = useSearchTerm(q);
  const [role, setRole] = useState<Role | ''>('');
  const [page, setPage] = useState(1);
  const list = useList<User>(`/users${qs({ q: search, role, page, per_page: 25 })}`);
  return (
    <Screen title={t.users.title} actions={<Button label={t.users.new} onPress={() => router.push('/users/new')} />}>
      <Field
        label={t.common.search}
        value={q}
        onChangeText={(v) => {
          setQ(v);
          setPage(1);
        }}
        autoCorrect={false}
      />
      <Segmented
        value={role}
        options={[{ value: '', label: t.common.all }, ...ROLES.map((r) => ({ value: r, label: t.roles[r] }))]}
        onChange={(v) => {
          setRole(v);
          setPage(1);
        }}
      />
      <ListBody
        query={list}
        items={list.data?.items}
        render={(u) => (
          <Row
            key={u.id}
            title={u.full_name}
            subtitle={[t.roles[u.role], u.email ?? u.username, u.last_login_at ? `${t.users.lastLogin} ${dateTime(u.last_login_at)}` : null].filter(Boolean).join(' · ')}
            badge={
              !u.is_active ? (
                <Badge label={t.users.inactive} />
              ) : !u.login_enabled ? (
                <Badge label={t.users.pending} tone="warning" />
              ) : null
            }
            onPress={() => router.push(`/users/${u.id}`)}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
    </Screen>
  );
}
