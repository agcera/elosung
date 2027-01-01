import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs, type Role } from '../../../src/api/client';
import { useAction, useList, useSearchTerm } from '../../../src/api/hooks';
import type { User } from '../../../src/api/types';
import { dateTime } from '../../../src/format';
import { useI18n } from '../../../src/i18n';
import { ActionError, Badge, FilterBar, KV, Pager, Row, TableList, Toolbar } from '../../../src/ui/data';
import { DetailsSheet } from '../../../src/ui/DetailsSheet';
import { SelectField, useStores } from '../../../src/ui/form';
import { GroupTabs } from '../../../src/ui/GroupTabs';
import { Banner, Button, Screen } from '../../../src/ui/kit';
import { useViewing } from '../../../src/ui/useViewing';

const ROLES: Role[] = ['ADMIN', 'STORE_MANAGER', 'MARKETER'];

export default function UsersScreen() {
  const { t } = useI18n();
  const router = useRouter();
  const [q, setQ] = useState('');
  const search = useSearchTerm(q);
  const [role, setRole] = useState<Role | ''>('');
  const [page, setPage] = useState(1);
  const [viewing, setViewing] = useViewing();
  const list = useList<User>(`/users${qs({ q: search, role, page, per_page: 25 })}`);
  const badge = (u: User) =>
    !u.is_active ? <Badge label={t.users.inactive} /> : !u.login_enabled ? <Badge label={t.users.pending} tone="warning" /> : null;
  return (
    <Screen title={t.users.title} actions={<Button label={t.users.new} onPress={() => router.push('/users/new')} />}>
      <GroupTabs route="users" />
      <FilterBar
        search={q}
        onSearch={(v) => {
          setQ(v);
          setPage(1);
        }}
        active={Number(!!role)}
      >
        <SelectField<Role | ''>
          label={t.users.role}
          value={role}
          options={[{ value: '', label: t.common.all }, ...ROLES.map((r) => ({ value: r, label: t.roles[r] }))]}
          onChange={(v) => {
            setRole(v);
            setPage(1);
          }}
        />
      </FilterBar>
      <TableList
        query={list}
        items={list.data?.items}
        keyOf={(u) => u.id}
        onPress={(u) => setViewing(u.id)}
        empty={{ icon: 'users', ...t.empty.users }}
        filtered={!!(q || role)}
        columns={[
          { key: 'name', label: t.users.fullName, flex: 1.6, cell: (u) => u.full_name },
          { key: 'role', label: t.users.role, cell: (u) => t.roles[u.role] },
          { key: 'email', label: t.users.email, flex: 1.8, cell: (u) => u.email ?? u.username ?? '—' },
          { key: 'last', label: t.users.lastLogin, flex: 1.2, cell: (u) => (u.last_login_at ? dateTime(u.last_login_at) : t.users.never) },
          { key: 'status', label: t.common.status, flex: 1.2, cell: (u) => badge(u) ?? <Badge label={t.users.active} tone="success" /> },
        ]}
        row={(u) => (
          <Row
            key={u.id}
            title={u.full_name}
            subtitle={[t.roles[u.role], u.email ?? u.username, u.last_login_at ? `${t.users.lastLogin} ${dateTime(u.last_login_at)}` : null].filter(Boolean).join(' · ')}
            badge={badge(u)}
            onPress={() => setViewing(u.id)}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
      <DetailsSheet<User> path={viewing && `/users/${viewing}`} title={(u) => u?.full_name ?? t.users.title} onClose={() => setViewing(null)}>
        {(u) => (
          <UserDetails
            user={u}
            onEdit={() => {
              setViewing(null);
              router.push(`/users/${u.id}`);
            }}
          />
        )}
      </DetailsSheet>
    </Screen>
  );
}

function UserDetails({ user: u, onEdit }: { user: User; onEdit: () => void }) {
  const { t } = useI18n();
  const stores = useStores();
  const resend = useAction<object>('POST', `/users/${u.id}/resend-activation`);
  const store = stores.data?.find((s) => s.id === u.store_id);
  const pending = !u.login_enabled && u.is_active && u.role !== 'CUSTOMER';
  return (
    <>
      <KV label={t.users.role} value={t.roles[u.role]} />
      <KV label={t.users.email} value={u.email ?? '—'} />
      <KV label={t.users.username} value={u.username ?? '—'} />
      <KV label={t.users.phone} value={u.phone ?? '—'} />
      {store ? <KV label={t.users.store} value={store.name} /> : null}
      <KV label={t.users.lastLogin} value={u.last_login_at ? dateTime(u.last_login_at) : t.users.never} />
      <KV label={t.common.status} value={u.is_active ? t.users.active : t.users.inactive} />
      {pending ? <Banner tone="warning">{t.users.pending}</Banner> : null}
      {resend.isSuccess ? <Banner tone="success">{t.users.resent}</Banner> : null}
      <ActionError error={resend.error} />
      <Toolbar>
        <Button label={t.common.edit} onPress={onEdit} />
        {pending ? <Button variant="secondary" label={t.users.resend} busy={resend.isPending} onPress={() => resend.mutate({})} /> : null}
      </Toolbar>
    </>
  );
}
