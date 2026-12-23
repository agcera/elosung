import type { ReactNode } from 'react';
import { ActivityIndicator } from 'react-native';

import { useApi } from '../api/hooks';
import { color } from '../theme';
import { ErrorRetry, Sheet } from './data';

/** Details dialog of one record, loaded from `path`; closed while `path` is null. */
export function DetailsSheet<T>({
  path,
  title,
  onClose,
  children,
}: {
  path: string | null;
  title: (record: T | undefined) => string;
  onClose: () => void;
  children: (record: T) => ReactNode;
}) {
  const one = useApi<T>(path);
  return (
    <Sheet visible={path !== null} title={title(one.data)} onClose={onClose}>
      {one.data ? children(one.data) : one.isError ? <ErrorRetry error={one.error} onRetry={() => one.refetch()} /> : <ActivityIndicator color={color.brand} />}
    </Sheet>
  );
}
