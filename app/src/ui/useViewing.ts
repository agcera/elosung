import { useLocalSearchParams } from 'expo-router';
import { useState } from 'react';

/** The record open in a list's details dialog; links open one with `?view=<id>`. */
export function useViewing(): [string | null, (id: string | null) => void] {
  const { view } = useLocalSearchParams<{ view?: string }>();
  const [id, setId] = useState<string | null>(view ?? null);
  const [seen, setSeen] = useState(view);
  if (view !== seen) {
    setSeen(view);
    setId(view ?? null);
  }
  return [id, setId];
}
