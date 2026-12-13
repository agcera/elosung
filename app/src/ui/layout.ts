import { useWindowDimensions } from 'react-native';

export type LayoutKind = 'phone' | 'tablet' | 'desktop';

/** Three real layouts: phone (bottom tabs), tablet (side rail, two panes), desktop (sidebar, dense tables). */
export function useLayoutKind(): LayoutKind {
  const { width } = useWindowDimensions();
  if (width < 768) return 'phone';
  if (width < 1200) return 'tablet';
  return 'desktop';
}
