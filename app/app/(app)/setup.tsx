import { useState } from 'react';

import { useAction, useApi } from '../../src/api/hooks';
import type { Category, ExpenseCategory, Store } from '../../src/api/types';
import { fill, useI18n } from '../../src/i18n';
import { ActionError, Badge, Check, ListBody, Row, Section, Sheet } from '../../src/ui/data';
import { localName } from '../../src/ui/form';
import { GroupTabs } from '../../src/ui/GroupTabs';
import { Button, Field, Screen } from '../../src/ui/kit';
import { RoleGate } from '../../src/ui/SectionStack';
import { StoreName } from '../../src/ui/StoreName';

export default function SetupScreen() {
  const { t } = useI18n();
  return (
    <RoleGate route="setup">
      <Screen title={t.setup.title}>
        <GroupTabs route="setup" />
        <Stores />
        <Categories kind="product" />
        <Categories kind="expense" />
      </Screen>
    </RoleGate>
  );
}

function Stores() {
  const { t } = useI18n();
  const stores = useApi<Store[]>('/stores');
  const [editing, setEditing] = useState<Store | 'new' | null>(null);
  return (
    <Section title={t.setup.stores} action={<Button variant="secondary" label={t.setup.newStore} onPress={() => setEditing('new')} />}>
      <ListBody
        query={stores}
        items={stores.data}
        empty={{ icon: 'store', title: t.common.empty }}
        render={(s) => (
          <Row
            key={s.id}
            title={
              <>
                <StoreName name={s.name} main={s.store_type === 'MAIN'} />
                {` (${s.code})`}
              </>
            }
            subtitle={[t.setup[s.store_type], s.location, s.phone].filter(Boolean).join(' · ')}
            badge={!s.is_active ? <Badge label={t.common.inactive} /> : null}
            onPress={() => setEditing(s)}
          />
        )}
      />
      {editing ? (
        <StoreSheet store={editing === 'new' ? undefined : editing} onClose={() => setEditing(null)} />
      ) : null}
    </Section>
  );
}

function StoreSheet({ store, onClose }: { store?: Store; onClose: () => void }) {
  const { t } = useI18n();
  const [f, setF] = useState({
    code: store?.code ?? '',
    name: store?.name ?? '',
    location: store?.location ?? '',
    phone: store?.phone ?? '',
    is_active: store?.is_active ?? true,
  });
  const [tried, setTried] = useState(false);
  const create = useAction<object>('POST', '/stores');
  const update = useAction<object>('PATCH', `/stores/${store?.id}`);
  const action = store ? update : create;
  const set = <K extends keyof typeof f>(k: K) => (v: (typeof f)[K]) => setF((x) => ({ ...x, [k]: v }));
  const req = (v: string) => (tried && !v.trim() ? t.common.required : null);
  const submit = () => {
    setTried(true);
    if ((!store && !f.code.trim()) || !f.name.trim() || !f.location.trim()) return;
    const common = { name: f.name.trim(), location: f.location.trim(), phone: f.phone.trim() || null };
    const body = store ? { ...common, is_active: f.is_active } : { ...common, code: f.code.trim() };
    action.mutate(body, { onSuccess: onClose });
  };
  return (
    <Sheet visible title={store ? store.name : t.setup.newStore} onClose={onClose}>
      {!store ? (
        <Field label={t.setup.code} value={f.code} onChangeText={set('code')} autoCapitalize="characters" error={req(f.code)} />
      ) : null}
      <Field label={t.setup.name} value={f.name} onChangeText={set('name')} error={req(f.name)} />
      <Field label={t.setup.location} value={f.location} onChangeText={set('location')} error={req(f.location)} />
      <Field label={fill(t.common.optional, { label: t.setup.phone })} value={f.phone} onChangeText={set('phone')} keyboardType="phone-pad" />
      {store && store.store_type !== 'MAIN' ? <Check label={t.common.active} value={f.is_active} onChange={set('is_active')} /> : null}
      <ActionError error={action.error} />
      <Button label={store ? t.common.save : t.common.create} busy={action.isPending} onPress={submit} />
    </Sheet>
  );
}

type AnyCategory = Category | ExpenseCategory;

function Categories({ kind }: { kind: 'product' | 'expense' }) {
  const { t, lang } = useI18n();
  const base = kind === 'product' ? '/categories' : '/expense-categories';
  const list = useApi<AnyCategory[]>(`${base}?include_inactive=true`);
  const [editing, setEditing] = useState<AnyCategory | 'new' | null>(null);
  return (
    <Section
      title={kind === 'product' ? t.setup.productCategories : t.setup.expenseCategories}
      action={<Button variant="secondary" label={t.setup.newCategory} onPress={() => setEditing('new')} />}
    >
      <ListBody
        query={list}
        items={list.data}
        empty={{ icon: 'setup', title: t.common.empty }}
        render={(c) => (
          <Row
            key={c.id}
            title={localName(lang, c)}
            subtitle={lang === 'rw' ? c.name_en : c.name_rw}
            badge={!c.is_active ? <Badge label={t.common.inactive} /> : null}
            onPress={() => setEditing(c)}
          />
        )}
      />
      {editing ? <CategorySheet base={base} category={editing === 'new' ? undefined : editing} onClose={() => setEditing(null)} /> : null}
    </Section>
  );
}

function CategorySheet({ base, category, onClose }: { base: string; category?: AnyCategory; onClose: () => void }) {
  const { t } = useI18n();
  const [f, setF] = useState({ name_en: category?.name_en ?? '', name_rw: category?.name_rw ?? '', is_active: category?.is_active ?? true });
  const [tried, setTried] = useState(false);
  const create = useAction<object>('POST', base);
  const update = useAction<object>('PATCH', `${base}/${category?.id}`);
  const action = category ? update : create;
  const set = <K extends keyof typeof f>(k: K) => (v: (typeof f)[K]) => setF((x) => ({ ...x, [k]: v }));
  const req = (v: string) => (tried && !v.trim() ? t.common.required : null);
  const submit = () => {
    setTried(true);
    if (!f.name_en.trim() || !f.name_rw.trim()) return;
    const body = { name_en: f.name_en.trim(), name_rw: f.name_rw.trim(), ...(category ? { is_active: f.is_active } : {}) };
    action.mutate(body, { onSuccess: onClose });
  };
  return (
    <Sheet visible title={category ? category.name_en : t.setup.newCategory} onClose={onClose}>
      <Field label={t.setup.nameEn} value={f.name_en} onChangeText={set('name_en')} error={req(f.name_en)} />
      <Field label={t.setup.nameRw} value={f.name_rw} onChangeText={set('name_rw')} error={req(f.name_rw)} />
      {category ? <Check label={t.common.active} value={f.is_active} onChange={set('is_active')} /> : null}
      <ActionError error={action.error} />
      <Button label={category ? t.common.save : t.common.create} busy={action.isPending} onPress={submit} />
    </Sheet>
  );
}
