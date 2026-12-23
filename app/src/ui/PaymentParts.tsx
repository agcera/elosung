import { useState } from 'react';
import { Text, View } from 'react-native';

import type { PaymentMethod } from '../api/types';
import { money } from '../format';
import { fill, useI18n } from '../i18n';
import { color, font, radius, space, type } from '../theme';
import { KV, Segmented } from './data';
import { cents, dateProblem, DateField, fromCents, isDecimal, NumField, SelectField, today } from './form';
import { Button, Field, FieldRow } from './kit';

const METHODS: PaymentMethod[] = ['CASH', 'MOBILE_MONEY', 'BANK', 'CHEQUE'];
const MAX_PARTS = 10;
const MAX_INSTALLMENTS = 36;

type Part = { key: number; method: PaymentMethod; amount: string; reference: string };
type Row = { key: number; date: string; amount: string };

/** What is paid now, per method, and when the rest will be paid. */
export type PaymentPlan = { parts: Part[]; mode: 'once' | 'split'; due: string; rows: Row[]; nextKey: number };

const emptyPlan: PaymentPlan = { parts: [{ key: 0, method: 'CASH', amount: '', reference: '' }], mode: 'once', due: '', rows: [], nextKey: 1 };

export function usePaymentPlan() {
  return useState<PaymentPlan>(emptyPlan);
}

const amountOk = (s: string) => isDecimal(s) && cents(s) > 0;
const partOk = (p: Part) => (p.amount.trim() ? amountOk(p.amount) : !p.reference.trim());

export type CheckedPlan = {
  paying: number;
  /** Cents left as debt; negative when too much is entered, null while the amount owed is unknown. */
  remaining: number | null;
  ok: boolean;
  parts: { method: PaymentMethod; amount: string; external_ref?: string }[];
  installments: { due_date: string; amount: string }[];
};

/** Checks a plan against what is owed (in cents) and turns it into request fields. */
export function checkPlan(plan: PaymentPlan, owed: number | null): CheckedPlan {
  const used = plan.parts.filter((p) => amountOk(p.amount));
  const paying = used.reduce((sum, p) => sum + cents(p.amount), 0);
  const remaining = owed === null ? null : owed - paying;
  const parts = used.map((p) => ({
    method: p.method,
    amount: fromCents(cents(p.amount)),
    external_ref: p.method !== 'CASH' && p.reference.trim() ? p.reference.trim() : undefined,
  }));
  let ok = remaining !== null && remaining >= 0 && plan.parts.every(partOk);
  let installments: CheckedPlan['installments'] = [];
  if (remaining !== null && remaining > 0) {
    if (plan.mode === 'once') {
      ok = ok && !dateProblem(plan.due, today());
      installments = [{ due_date: plan.due, amount: fromCents(remaining) }];
    } else {
      const planned = plan.rows.reduce((sum, r) => sum + cents(r.amount), 0);
      ok =
        ok &&
        planned === remaining &&
        plan.rows.every((r) => amountOk(r.amount) && !dateProblem(r.date, today())) &&
        new Set(plan.rows.map((r) => r.date)).size === plan.rows.length;
      installments = plan.rows.map((r) => ({ due_date: r.date, amount: fromCents(cents(r.amount)) }));
    }
  }
  return { paying, remaining, ok, parts, installments };
}

/**
 * Payment by one or more methods, with the amount remaining as debt and, when there is any, the
 * date or installments it will be paid on.
 */
export function PaymentParts({
  plan,
  onChange,
  owed,
  tried,
  requirePayment,
  datesNote,
}: {
  plan: PaymentPlan;
  onChange: (p: PaymentPlan) => void;
  /** Cents to pay; null while it is not known yet. */
  owed: number | null;
  tried: boolean;
  /** An amount must be paid now (recording a payment), rather than all of it becoming debt. */
  requirePayment?: boolean;
  datesNote?: string;
}) {
  const { t } = useI18n();
  const { paying, remaining } = checkPlan(plan, owed);
  const setPart = (key: number, patch: Partial<Part>) => onChange({ ...plan, parts: plan.parts.map((p) => (p.key === key ? { ...p, ...patch } : p)) });
  const setRow = (key: number, patch: Partial<Row>) => onChange({ ...plan, rows: plan.rows.map((r) => (r.key === key ? { ...r, ...patch } : r)) });
  const planned = plan.rows.reduce((sum, r) => sum + cents(r.amount), 0);
  const unplanned = (remaining ?? 0) - planned;
  const addPart = () => {
    const method = METHODS.find((m) => !plan.parts.some((p) => p.method === m)) ?? 'CASH';
    onChange({ ...plan, parts: [...plan.parts, { key: plan.nextKey, method, amount: '', reference: '' }], nextKey: plan.nextKey + 1 });
  };
  const addRow = (base: PaymentPlan) => ({
    ...base,
    rows: [...base.rows, { key: base.nextKey, date: '', amount: unplanned > 0 ? fromCents(unplanned) : '' }],
    nextKey: base.nextKey + 1,
  });

  return (
    <View style={{ gap: space.md }}>
      {plan.parts.map((p, i) => (
        <View key={p.key} style={{ gap: space.xs }}>
          <FieldRow min={150}>
            <SelectField label={t.payments.method} value={p.method} options={METHODS.map((m) => ({ value: m, label: t.methods[m] }))} onChange={(method) => setPart(p.key, { method })} />
            <NumField
              label={t.common.amount}
              value={p.amount}
              onChange={(amount) => setPart(p.key, { amount })}
              error={(tried && !partOk(p)) || (tried && requirePayment && i === 0 && paying === 0) ? t.errors.invalid_amount : null}
            />
            {p.method !== 'CASH' ? (
              <Field label={fill(t.common.optional, { label: t.payments.reference })} value={p.reference} onChangeText={(reference) => setPart(p.key, { reference })} />
            ) : null}
          </FieldRow>
          <View style={{ flexDirection: 'row', flexWrap: 'wrap', gap: space.sm }}>
            {remaining !== null && remaining > 0 ? (
              <Button small variant="soft" label={t.payments.payRest} onPress={() => setPart(p.key, { amount: fromCents(cents(p.amount) + remaining) })} />
            ) : null}
            {plan.parts.length > 1 ? (
              <Button small variant="ghost" label={t.common.remove} onPress={() => onChange({ ...plan, parts: plan.parts.filter((x) => x.key !== p.key) })} />
            ) : null}
            {i === plan.parts.length - 1 && plan.parts.length < MAX_PARTS ? (
              <Button small variant="secondary" label={t.payments.addMethod} onPress={addPart} />
            ) : null}
          </View>
        </View>
      ))}

      {remaining === null ? null : (
        <View
          style={{
            gap: space.sm,
            padding: space.md,
            borderRadius: radius.md,
            backgroundColor: remaining === 0 ? color.successTint : color.dangerTint,
          }}
        >
          <KV label={t.payments.toPay} value={money(fromCents(owed ?? 0))} />
          <KV label={t.payments.payingNow} value={money(fromCents(paying))} />
          {remaining < 0 ? (
            <Text style={[type.body, { color: color.danger, fontFamily: font.semibold }]}>{fill(t.payments.tooMuch, { amount: money(fromCents(-remaining)) })}</Text>
          ) : (
            <KV label={t.payments.amountRemaining} value={remaining === 0 ? `0 · ${t.payments.fullyPaid}` : money(fromCents(remaining))} strong tone={remaining === 0 ? 'success' : 'danger'} />
          )}
        </View>
      )}

      {remaining !== null && remaining > 0 ? (
        <View style={{ gap: space.sm }}>
          <Segmented
            label={t.payments.whenPaid}
            value={plan.mode}
            options={[
              { value: 'once', label: t.payments.oneTime },
              { value: 'split', label: t.payments.installments },
            ]}
            onChange={(mode) => onChange(mode === 'split' && !plan.rows.length ? addRow({ ...plan, mode }) : { ...plan, mode })}
          />
          {plan.mode === 'once' ? (
            <DateField
              label={t.payments.dueDate}
              value={plan.due}
              onChange={(due) => onChange({ ...plan, due })}
              min={today()}
              error={tried && !plan.due ? t.errors.due_date_required : null}
            />
          ) : (
            <>
              {plan.rows.map((r) => (
                <View key={r.key} style={{ gap: space.xs }}>
                  <FieldRow min={150}>
                    <DateField
                      label={t.payments.dueDate}
                      value={r.date}
                      onChange={(date) => setRow(r.key, { date })}
                      min={today()}
                      error={
                        tried && !r.date
                          ? t.errors.due_date_required
                          : r.date && plan.rows.some((x) => x.key !== r.key && x.date === r.date)
                            ? t.errors.duplicate_due_date
                            : null
                      }
                    />
                    <NumField
                      label={t.common.amount}
                      value={r.amount}
                      onChange={(amount) => setRow(r.key, { amount })}
                      error={tried && !amountOk(r.amount) ? t.errors.invalid_amount : null}
                    />
                  </FieldRow>
                  {plan.rows.length > 1 ? (
                    <View style={{ alignSelf: 'flex-start' }}>
                      <Button small variant="ghost" label={t.common.remove} onPress={() => onChange({ ...plan, rows: plan.rows.filter((x) => x.key !== r.key) })} />
                    </View>
                  ) : null}
                </View>
              ))}
              {unplanned !== 0 ? (
                <Text style={[type.small, { color: color.danger }]}>
                  {unplanned > 0
                    ? fill(t.payments.unplanned, { amount: money(fromCents(unplanned)) })
                    : fill(t.payments.overplanned, { amount: money(fromCents(-unplanned)) })}
                </Text>
              ) : null}
              {plan.rows.length < MAX_INSTALLMENTS ? (
                <View style={{ alignSelf: 'flex-start' }}>
                  <Button small variant="secondary" label={t.payments.addInstallment} onPress={() => onChange(addRow(plan))} />
                </View>
              ) : null}
            </>
          )}
          {datesNote ? <Text style={[type.small, { color: color.muted }]}>{datesNote}</Text> : null}
        </View>
      ) : null}
    </View>
  );
}
