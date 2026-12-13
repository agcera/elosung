import { useRouter } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator, Text } from 'react-native';

import { useAction, useApi } from '../../../src/api/hooks';
import type { Expense, ExpenseCategory } from '../../../src/api/types';
import { useUser } from '../../../src/auth/AuthProvider';
import { useI18n } from '../../../src/i18n';
import { color, type } from '../../../src/theme';
import { ActionError, Section, Segmented } from '../../../src/ui/data';
import { dec, DateField, isDate, isDecimal, localName, NumField, StoreSelect, today } from '../../../src/ui/form';
import { Button, Field, Screen } from '../../../src/ui/kit';

export default function NewExpenseScreen() {
  const { t, lang } = useI18n();
  const user = useUser();
  const router = useRouter();
  const admin = user.role === 'ADMIN';
  const categories = useApi<ExpenseCategory[]>('/expense-categories');
  const [store, setStore] = useState('');
  const [category, setCategory] = useState('');
  const [amount, setAmount] = useState('');
  const [day, setDay] = useState(today());
  const [description, setDescription] = useState('');
  const [tried, setTried] = useState(false);
  const record = useAction<object, Expense>('POST', '/expenses');
  const amountOk = isDecimal(amount) && Number(dec(amount)) > 0;

  const submit = () => {
    setTried(true);
    if ((admin && !store) || !category || !amountOk || !isDate(day) || !description.trim()) return;
    record.mutate(
      { store_id: admin ? store : undefined, category_id: category, amount: dec(amount), expense_date: day, description: description.trim() },
      { onSuccess: () => router.replace('/expenses') },
    );
  };

  return (
    <Screen title={t.expenses.new} back="/expenses">
      <Section>
        {admin ? (
          <>
            <StoreSelect value={store} onChange={setStore} />
            {tried && !store ? <Text style={[type.small, { color: color.danger }]}>{t.common.required}</Text> : null}
          </>
        ) : null}
        {categories.isPending ? (
          <ActivityIndicator color={color.brand} />
        ) : (
          <Segmented
            label={t.expenses.category}
            value={category}
            options={(categories.data ?? []).map((c) => ({ value: c.id, label: localName(lang, c) }))}
            onChange={setCategory}
          />
        )}
        {tried && !category ? <Text style={[type.small, { color: color.danger }]}>{t.common.required}</Text> : null}
        <NumField label={t.common.amount} value={amount} onChange={setAmount} error={tried && !amountOk ? t.errors.invalid_amount : null} />
        <DateField label={t.expenses.expenseDate} value={day} onChange={setDay} />
        <Field
          label={t.expenses.description}
          value={description}
          onChangeText={setDescription}
          multiline
          error={tried && !description.trim() ? t.common.required : null}
        />
        <ActionError error={record.error} />
        <Button label={t.common.save} busy={record.isPending} onPress={submit} />
      </Section>
    </Screen>
  );
}
