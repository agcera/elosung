import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator, Text } from 'react-native';

import { useAction, useApi } from '../../../src/api/hooks';
import type { Sale } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { Attachments, canSeeAttachments } from '../../../src/ui/Attachments';
import { qty } from '../../../src/format';
import { fill, useI18n } from '../../../src/i18n';
import { color, type } from '../../../src/theme';
import { ActionError, Check, ErrorRetry, ReasonDialog, ReverseButton, Section, Toolbar } from '../../../src/ui/data';
import { cents, dec, isDecimal, NumField } from '../../../src/ui/form';
import { Banner, Button, Field, Screen } from '../../../src/ui/kit';
import { checkPlan, PaymentParts, usePaymentPlan } from '../../../src/ui/PaymentParts';
import { InvoicePdfButton, SaleDebt, SaleHeader, SaleLines, SaleTotals } from '../../../src/ui/SaleView';
import { fromSaleLine, linesBody, linesValid, SaleLinesEditor, useLineStock, type DraftLine } from '../../../src/ui/SaleLines';

export default function SaleScreen() {
  const { id, post_failed } = useLocalSearchParams<{ id: string; post_failed?: string }>();
  const { t } = useI18n();
  const sale = useApi<Sale>(`/sales/${id}`);
  const user = useUser();
  const s = sale.data;
  if (!s) {
    return (
      <Screen title={t.sales.title} back="/sales">
        {sale.isError ? <ErrorRetry error={sale.error} onRetry={() => sale.refetch()} /> : <ActivityIndicator color={color.brand} />}
      </Screen>
    );
  }
  return (
    <Screen title={s.number ?? t.status.DRAFT} back="/sales">
      {post_failed && s.status === 'DRAFT' ? <Banner tone="warning">{fill(t.sales.postFailed, { reason: (t.errors as Record<string, string>)[post_failed] ?? '' }).trim()}</Banner> : null}
      <SaleHeader sale={s} />
      {s.status === 'DRAFT' ? <Draft key={s.revision} sale={s} /> : <Posted sale={s} />}
      {canSeeAttachments(user, [s.store_id]) ? <Attachments owner="sales" id={s.id} /> : null}
    </Screen>
  );
}

function Draft({ sale: s }: { sale: Sale }) {
  const { t } = useI18n();
  const router = useRouter();
  const [lines, setLines] = useState<DraftLine[]>(() => s.items.map(fromSaleLine));
  const stock = useLineStock();
  const [dirty, setDirty] = useState(false);
  const [tried, setTried] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const save = useAction<object, Sale>('PUT', `/sales/${s.id}`);
  const remove = useAction<undefined>('DELETE', `/sales/${s.id}`);

  const put = (items: DraftLine[]) =>
    save.mutate({ customer_id: s.customer_id, notes: s.notes, items: linesBody(items) }, { onSuccess: () => setDirty(false) });
  const outdated = s.items.some((l) => l.price_outdated);

  return (
    <>
      {outdated ? (
        <Section>
          <Banner tone="warning">{t.errors.price_changed}</Banner>
          <Button variant="secondary" label={t.common.save} busy={save.isPending} onPress={() => put(s.items.map(fromSaleLine))} />
        </Section>
      ) : null}
      <SaleLinesEditor
        lines={lines}
        onChange={(l) => {
          setDirty(true);
          setLines(l);
        }}
        storeId={s.store_id}
        tried={tried}
        stock={stock}
      />
      {dirty ? (
        <Section>
          <ActionError error={save.error} />
          <Toolbar>
            <Button
              label={t.common.save}
              busy={save.isPending}
              onPress={() => {
                setTried(true);
                if (linesValid(lines, stock.at)) put(lines);
              }}
            />
            <Button
              variant="secondary"
              label={t.common.cancel}
              onPress={() => {
                setLines(s.items.map(fromSaleLine));
                setDirty(false);
                setTried(false);
              }}
            />
          </Toolbar>
        </Section>
      ) : (
        <>
          <SaleTotals sale={s} />
          <Discount sale={s} />
          <Post sale={s} />
        </>
      )}
      <Toolbar>
        <Button variant="ghost" label={t.sales.deleteDraft} onPress={() => setDeleting(true)} />
      </Toolbar>
      <ReasonDialog
        visible={deleting}
        needsReason={false}
        title={t.sales.deleteDraft}
        intro={t.sales.deleteConfirm}
        confirmLabel={t.sales.deleteDraft}
        busy={remove.isPending}
        error={remove.error}
        onClose={() => setDeleting(false)}
        onConfirm={() => remove.mutate(undefined, { onSuccess: () => router.replace('/sales') })}
      />
    </>
  );
}

function Discount({ sale: s }: { sale: Sale }) {
  const { t } = useI18n();
  const user = useUser();
  const [percent, setPercent] = useState('');
  const [reason, setReason] = useState('');
  const request = useAction<object>('POST', `/sales/${s.id}/discount-requests`);
  const pending = s.discount_requests.find((d) => d.status === 'PENDING');
  const approved = s.discount_requests.find((d) => d.status === 'APPROVED' && d.sale_revision === s.revision);
  const bad = percent !== '' && (!isDecimal(percent) || Number(dec(percent)) <= 0 || Number(dec(percent)) > 100);
  return (
    <Section title={t.sales.discount}>
      {pending ? (
        <Banner tone="warning">{fill(t.sales.pendingDiscount, { percent: qty(pending.percent) })}</Banner>
      ) : approved ? (
        <Banner tone="success">{fill(t.sales.approvedDiscount, { percent: qty(approved.percent) })}</Banner>
      ) : (
        <>
          <NumField label={t.sales.percent} value={percent} onChange={setPercent} error={bad ? t.errors.invalid_percent : null} />
          <Field label={t.common.reason} value={reason} onChangeText={setReason} multiline />
          <ActionError error={request.error} />
          <Button
            variant="secondary"
            label={user.role === 'ADMIN' ? t.sales.applyDiscount : t.sales.requestDiscount}
            busy={request.isPending}
            disabled={!percent || bad || !reason.trim()}
            onPress={() =>
              request.mutate(
                { percent: dec(percent), reason: reason.trim() },
                {
                  onSuccess: () => {
                    setPercent('');
                    setReason('');
                  },
                },
              )
            }
          />
        </>
      )}
    </Section>
  );
}

function Post({ sale: s }: { sale: Sale }) {
  const { t } = useI18n();
  const [plan, setPlan] = usePaymentPlan();
  const [tried, setTried] = useState(false);
  const [acceptQuote, setAcceptQuote] = useState(false);
  const post = useAction<object, Sale>('POST', `/sales/${s.id}/post`, { idempotent: true });
  const quoteChanged = s.items.some((l) => l.quoted_unit_price !== null && l.quoted_unit_price !== l.unit_price);
  const pending = s.discount_requests.some((d) => d.status === 'PENDING');
  const owed = cents(s.payable);
  if (pending) {
    return (
      <Section title={t.payments.payment}>
        <Banner tone="warning">{t.sales.waitDiscount}</Banner>
      </Section>
    );
  }
  return (
    <Section title={t.payments.payment}>
      <PaymentParts plan={plan} onChange={setPlan} owed={owed} tried={tried} />
      <Text style={[type.small, { color: color.muted }]}>{t.sales.postIntro}</Text>
      {quoteChanged ? <Check label={t.sales.acceptQuote} value={acceptQuote} onChange={setAcceptQuote} /> : null}
      <ActionError error={post.error} />
      <Button
        label={t.sales.post}
        busy={post.isPending}
        disabled={quoteChanged && !acceptQuote}
        onPress={() => {
          setTried(true);
          const checked = checkPlan(plan, owed);
          if (checked.ok) post.mutate({ accept_quote_price_changes: acceptQuote, payments: checked.parts, installments: checked.installments });
        }}
      />
    </Section>
  );
}

function Posted({ sale: s }: { sale: Sale }) {
  const { t } = useI18n();
  const user = useUser();
  const router = useRouter();
  const [reversing, setReversing] = useState(false);
  const reverse = useAction<{ reason: string }>('POST', `/sales/${s.id}/reverse`);
  return (
    <>
      <SaleLines sale={s} />
      <SaleTotals sale={s} />
      <SaleDebt sale={s} />
      <Toolbar>
        <InvoicePdfButton sale={s} />
        {s.status === 'POSTED' && s.balance && Number(s.balance) > 0 ? (
          <Button label={t.customers.record} onPress={() => router.push(`/payments/new?customer=${s.customer_id}`)} />
        ) : null}
        {s.status === 'POSTED' && user.role === 'ADMIN' ? (
          <ReverseButton label={t.sales.reverse} blocked={Number(s.paid ?? 0) > 0 ? t.sales.reverseBlocked : null} onPress={() => setReversing(true)} />
        ) : null}
      </Toolbar>
      <ReasonDialog
        visible={reversing}
        title={t.sales.reverse}
        intro={t.sales.reverseIntro}
        confirmLabel={t.sales.reverse}
        busy={reverse.isPending}
        error={reverse.error}
        onClose={() => setReversing(false)}
        onConfirm={(reason) => reverse.mutate({ reason }, { onSuccess: () => setReversing(false) })}
      />
    </>
  );
}
