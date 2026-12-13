import { keepPreviousData, onlineManager, useMutation, useQuery, useQueryClient, type UseQueryOptions } from '@tanstack/react-query';
import { randomUUID } from 'expo-crypto';
import { useEffect, useState } from 'react';

import { api, qs } from './client';

/** A product's current price, and its quantity in one store when a store is given. */
export function useProductAt(productId: string, storeId: string | null | undefined) {
  return useApi<{ quantity: string; current_price: string | null }>(`/products/${productId}${qs({ store_id: storeId || undefined })}`).data;
}

/** A product's quantity in one store (null while loading or without a store). */
export function useStoreQty(productId: string, storeId: string | null | undefined) {
  const p = useProductAt(productId, storeId);
  return storeId && p ? Number(p.quantity) : null;
}

/** Search text to send to the API: trimmed, and only once typing pauses for `ms`. */
export function useSearchTerm(text: string, ms = 300) {
  const [term, setTerm] = useState(text.trim());
  useEffect(() => {
    const id = setTimeout(() => setTerm(text.trim()), ms);
    return () => clearTimeout(id);
  }, [text, ms]);
  return term;
}

/** GET a path; the persisted cache shows the last result at once and refreshes in the background. */
export function useApi<T>(path: string | null, options?: Omit<UseQueryOptions<T>, 'queryKey' | 'queryFn'>) {
  return useQuery<T>({
    queryKey: [path],
    queryFn: () => api<T>(path as string),
    ...options,
    enabled: path !== null && (options?.enabled ?? true),
  });
}

/** Paged list GET; keeps the previous page on screen while the next one loads. */
export function useList<T>(path: string | null) {
  return useApi<{ items: T[]; page: number; per_page: number; total: number }>(path, { placeholderData: keepPreviousData });
}

type Method = 'POST' | 'PUT' | 'PATCH' | 'DELETE';

/**
 * Write request that refreshes every cached query when it succeeds. With `idempotent`, one key is
 * kept per hook instance until success, so a retried tap cannot post the same document twice.
 */
export function useAction<TBody, TResult = unknown>(
  method: Method,
  path: string | ((body: TBody) => string),
  opts: { idempotent?: boolean } = {},
) {
  const qc = useQueryClient();
  const [key, setKey] = useState(() => randomUUID());
  return useMutation<TResult, Error, TBody>({
    mutationFn: (body: TBody) =>
      api<TResult>(typeof path === 'function' ? path(body) : path, {
        method,
        json: method === 'DELETE' ? undefined : (body ?? {}),
        headers: opts.idempotent ? { 'Idempotency-Key': key } : undefined,
      }),
    onSuccess: async () => {
      setKey(randomUUID());
      await qc.invalidateQueries();
    },
  });
}

export function useOnline(): boolean {
  const [online, setOnline] = useState(onlineManager.isOnline());
  useEffect(() => onlineManager.subscribe(setOnline), []);
  return online;
}

export type Dashboard = {
  role: string;
  store_id?: string;
  sales_today?: string;
  invoices_today?: number;
  sales_month?: string;
  payments_month?: string;
  expenses_month?: string;
  gross_profit_month?: string;
  net_profit_month?: string;
  customer_debt?: string;
  low_stock_products?: number;
  draft_sales?: number;
  pending_discounts?: number;
  proformas_month?: number;
  proformas_open?: number;
  proformas_converted_month?: number;
  open_invoices?: number;
};
