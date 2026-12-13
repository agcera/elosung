import AsyncStorage from '@react-native-async-storage/async-storage';
import { useSyncExternalStore } from 'react';

import type { PublicProduct } from '../api/types';

export type QuoteLine = { product: PublicProduct; qty: string };

const KEY = 'elosung.quoteList';
let lines: QuoteLine[] = [];
const listeners = new Set<() => void>();

function emit(next: QuoteLine[], save = true) {
  lines = next;
  listeners.forEach((l) => l());
  if (save) AsyncStorage.setItem(KEY, JSON.stringify(next)).catch(() => undefined);
}

AsyncStorage.getItem(KEY)
  .then((saved) => {
    const parsed: unknown = saved ? JSON.parse(saved) : null;
    if (Array.isArray(parsed) && !lines.length) emit(parsed as QuoteLine[], false);
  })
  .catch(() => undefined);

/** Products a visitor picked for a quote request; kept on the device until sent. */
export const quoteList = {
  add(product: PublicProduct) {
    if (!lines.some((l) => l.product.id === product.id)) emit([...lines, { product, qty: '1' }]);
  },
  remove(productId: string) {
    emit(lines.filter((l) => l.product.id !== productId));
  },
  setQty(productId: string, qty: string) {
    emit(lines.map((l) => (l.product.id === productId ? { ...l, qty } : l)));
  },
  clear() {
    emit([]);
  },
};

function subscribe(fn: () => void) {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}

export function useQuoteList(): QuoteLine[] {
  return useSyncExternalStore(subscribe, () => lines, () => lines);
}
