import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs } from '../../../src/api/client';
import { useAction, useApi } from '../../../src/api/hooks';
import type { Expense, ExpenseCategory, ExpensePage } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { date, money, moneyShort } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { Attachments, canSeeAttachments } from '../../../src/ui/Attachments';
import { Badge, FilterBar, KV, Pager, ReasonDialog, Row, statusTone, TableList, Toolbar } from '../../../src/ui/data';
import { DetailsSheet } from '../../../src/ui/DetailsSheet';
import { dateRange, localName, monthStart, rangeOk, SelectField, StoreSelect, today } from '../../../src/ui/form';
import { Button, Screen } from '../../../src/ui/kit';
import { useViewing } from '../../../src/ui/useViewing';

export default function ExpensesScreen() {
  const { t, lang } = useI18n();
  const user = useUser();
  const router = useRouter();
  const admin = user.role === 'ADMIN';
  const [from, setFrom] = useState(monthStart());
  const [to, setTo] = useState(today());
  const [store, setStore] = useState('');
  const [category, setCategory] = useState('');
  const [page, setPage] = useState(1);
  const [voiding, setVoiding] = useState<Expense | null>(null);
  const [viewing, setViewing] = useViewing();
  const categories = useApi<ExpenseCategory[]>('/expense-categories');
  const list = useApi<ExpensePage>(
    rangeOk(from, to) ? `/expenses${qs({ from, to, store_id: store, category_id: category, page, per_page: 25 })}` : null,
  );
  const voidIt = useAction<{ reason: string }>('POST', `/expenses/${voiding?.id}/void`);
  const change = <T,>(fn: (v: T) => void) => (v: T) => {
    fn(v);
    setPage(1);
  };
  const categoryOf = (e: Expense) => (lang === 'rw' ? e.category_rw : e.category_en);
  const badge = (e: Expense) => <Badge label={t.status[e.status]} tone={statusTone(e.status)} />;

  return (
    <Screen title={t.expenses.title} actions={<Button label={t.expenses.new} onPress={() => router.push('/expenses/new')} />}>
      <FilterBar footer={list.data ? <KV label={t.common.total} value={money(list.data.posted_total)} strong /> : null}>
        {dateRange(t, { from, to, onFrom: change(setFrom), onTo: change(setTo) })}
        {admin ? <StoreSelect allowAll branchesOnly value={store} onChange={change(setStore)} /> : null}
        {categories.data?.length ? (
          <SelectField
            label={t.expenses.category}
            value={category}
            options={[{ value: '', label: t.common.all }, ...categories.data.map((c) => ({ value: c.id, label: localName(lang, c) }))]}
            onChange={change(setCategory)}
          />
        ) : null}
      </FilterBar>
      <TableList
        query={list}
        items={list.data?.items}
        keyOf={(e) => e.id}
        onPress={(e) => setViewing(e.id)}
        empty={{ icon: 'expenses', ...t.empty.expenses }}
        filtered={!!(store || category)}
        columns={[
          { key: 'number', label: t.nav.expenses, flex: 1.5, cell: (e) => e.number },
          { key: 'category', label: t.expenses.category, cell: categoryOf },
          { key: 'description', label: t.expenses.description, flex: 2, cell: (e) => e.description },
          { key: 'date', label: t.common.date, cell: (e) => date(e.expense_date) },
          { key: 'store', label: t.common.store, cell: (e) => e.store_name },
          { key: 'amount', label: t.common.amount, right: true, cell: (e) => money(e.amount) },
          { key: 'status', label: t.common.status, flex: 0.8, cell: badge },
        ]}
        row={(e) => (
          <Row
            key={e.id}
            title={`${e.number} · ${categoryOf(e)}`}
            subtitle={[date(e.expense_date), e.store_name, fill(t.expenses.recordedBy, { name: e.recorded_by_name })].join(' · ')}
            note={[e.description, e.void_reason].filter(Boolean).join(' · ')}
            onPress={() => setViewing(e.id)}
            value={moneyShort(e.amount)}
            badge={e.status === 'VOIDED' ? badge(e) : null}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
      <DetailsSheet<Expense> path={viewing && `/expenses/${viewing}`} title={(e) => e?.number ?? t.expenses.title} onClose={() => setViewing(null)}>
        {(e) => (
          <>
            <KV label={t.expenses.category} value={categoryOf(e)} />
            <KV label={t.common.amount} value={money(e.amount)} strong />
            <KV label={t.common.date} value={date(e.expense_date)} />
            <KV label={t.common.store} value={e.store_name} />
            <KV label={t.expenses.recordedByLabel} value={e.recorded_by_name} />
            <KV label={t.expenses.description} value={e.description} />
            {e.void_reason ? <KV label={t.common.reason} value={e.void_reason} /> : null}
            {canSeeAttachments(user, [e.store_id]) ? <Attachments owner="expenses" id={e.id} /> : null}
            {admin && e.status === 'POSTED' ? (
              <Toolbar>
                <Button
                  variant="danger"
                  label={t.expenses.void}
                  onPress={() => {
                    setViewing(null);
                    setVoiding(e);
                  }}
                />
              </Toolbar>
            ) : null}
          </>
        )}
      </DetailsSheet>
      <ReasonDialog
        visible={!!voiding}
        title={`${t.expenses.void} · ${voiding?.number ?? ''}`}
        intro={t.expenses.voidIntro}
        confirmLabel={t.expenses.void}
        busy={voidIt.isPending}
        error={voidIt.error}
        onClose={() => setVoiding(null)}
        onConfirm={(reason) => voidIt.mutate({ reason }, { onSuccess: () => setVoiding(null) })}
      />
    </Screen>
  );
}
