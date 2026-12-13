import { useRouter } from 'expo-router';
import { useState } from 'react';

import { qs } from '../../../src/api/client';
import { useAction, useApi } from '../../../src/api/hooks';
import type { Expense, ExpenseCategory, ExpensePage } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { date, moneyShort } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { Attachments, canSeeAttachments } from '../../../src/ui/Attachments';
import { Badge, KV, ListBody, Pager, ReasonDialog, Row, Section, Sheet, statusTone, Toolbar } from '../../../src/ui/data';
import { DateRange, localName, monthStart, rangeOk, SelectField, StoreSelect, today } from '../../../src/ui/form';
import { Button, Screen } from '../../../src/ui/kit';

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
  const [files, setFiles] = useState<Expense | null>(null);
  const [viewing, setViewing] = useState<Expense | null>(null);
  const categories = useApi<ExpenseCategory[]>('/expense-categories');
  const list = useApi<ExpensePage>(
    rangeOk(from, to) ? `/expenses${qs({ from, to, store_id: store, category_id: category, page, per_page: 25 })}` : null,
  );
  const voidIt = useAction<{ reason: string }>('POST', `/expenses/${voiding?.id}/void`);
  const change = <T,>(fn: (v: T) => void) => (v: T) => {
    fn(v);
    setPage(1);
  };

  return (
    <Screen title={t.expenses.title} actions={<Button label={t.expenses.new} onPress={() => router.push('/expenses/new')} />}>
      <Section>
        <DateRange from={from} to={to} onFrom={change(setFrom)} onTo={change(setTo)} />
        {admin ? <StoreSelect allowAll value={store} onChange={change(setStore)} /> : null}
        {categories.data?.length ? (
          <SelectField
            label={t.expenses.category}
            value={category}
            options={[{ value: '', label: t.common.all }, ...categories.data.map((c) => ({ value: c.id, label: localName(lang, c) }))]}
            onChange={change(setCategory)}
          />
        ) : null}
        {list.data ? <KV label={t.common.total} value={moneyShort(list.data.posted_total)} strong /> : null}
      </Section>
      <ListBody
        query={list}
        items={list.data?.items}
        render={(e) => (
          <Row
            key={e.id}
            title={`${e.number} · ${lang === 'rw' ? e.category_rw : e.category_en}`}
            subtitle={[date(e.expense_date), e.store_name, fill(t.expenses.recordedBy, { name: e.recorded_by_name })].join(' · ')}
            note={[e.description, e.void_reason].filter(Boolean).join(' · ')}
            onPress={() => setViewing(e)}
            value={moneyShort(e.amount)}
            badge={
              <Toolbar>
                {canSeeAttachments(user, [e.store_id]) ? (
                  <Button variant="ghost" label={t.attachments.files} onPress={() => setFiles(e)} />
                ) : null}
                {e.status === 'VOIDED' ? (
                  <Badge label={t.status.VOIDED} tone={statusTone(e.status)} />
                ) : admin ? (
                  <Button variant="ghost" label={t.expenses.void} onPress={() => setVoiding(e)} />
                ) : null}
              </Toolbar>
            }
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
      <Sheet visible={!!viewing} title={viewing?.number ?? ''} onClose={() => setViewing(null)}>
        {viewing ? (
          <>
            <KV label={t.expenses.category} value={lang === 'rw' ? viewing.category_rw : viewing.category_en} />
            <KV label={t.common.amount} value={moneyShort(viewing.amount)} strong />
            <KV label={t.common.date} value={date(viewing.expense_date)} />
            <KV label={t.common.store} value={viewing.store_name} />
            <KV label={t.expenses.recordedByLabel} value={viewing.recorded_by_name} />
            <KV label={t.expenses.description} value={viewing.description} />
            {viewing.void_reason ? <KV label={t.common.reason} value={viewing.void_reason} /> : null}
          </>
        ) : null}
      </Sheet>
      <Sheet visible={!!files} title={`${t.attachments.title} · ${files?.number ?? ''}`} onClose={() => setFiles(null)}>
        {files ? <Attachments owner="expenses" id={files.id} /> : null}
      </Sheet>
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
