import { fill } from './i18n';
import type { Dictionary } from './i18n/en';

/** Whole days from `today` to a payment date (both YYYY-MM-DD); negative once it has passed. */
export const daysUntil = (due: string, today: string) => Math.round((Date.parse(due) - Date.parse(today)) / 86_400_000);

export function dueText(t: Dictionary, daysLeft: number): string {
  if (daysLeft === 0) return t.payments.dueToday;
  return daysLeft > 0 ? fill(t.payments.dueIn, { days: daysLeft }) : fill(t.payments.overdueBy, { days: -daysLeft });
}
