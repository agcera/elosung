import AsyncStorage from '@react-native-async-storage/async-storage';
import { createAsyncStoragePersister } from '@tanstack/query-async-storage-persister';
import { QueryClient } from '@tanstack/react-query';
import { PersistQueryClientProvider } from '@tanstack/react-query-persist-client';
import type { ReactNode } from 'react';

import { ApiError } from './api/client';

const DAY = 24 * 60 * 60 * 1000;

export const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      // Kept for the persisted cache: last data shows at once, then refreshes in the background.
      gcTime: DAY,
      staleTime: 30 * 1000,
      retry: (count, err) => !(err instanceof ApiError && err.status < 500) && count < 2,
    },
    mutations: { retry: false },
  },
});

const persister = createAsyncStoragePersister({ storage: AsyncStorage, key: 'elosung.cache' });

/** `userId` scopes the cache: a different user never sees the previous user's data. */
export function QueryProvider({ userId, children }: { userId: string; children: ReactNode }) {
  return (
    <PersistQueryClientProvider
      client={queryClient}
      persistOptions={{ persister, maxAge: DAY, buster: userId }}
    >
      {children}
    </PersistQueryClientProvider>
  );
}

/** Drops cached data from memory and storage, e.g. on sign-out. */
export async function clearCache() {
  queryClient.clear();
  await persister.removeClient();
}
