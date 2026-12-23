import { Text, View } from 'react-native';

import { useApi } from '../api/hooks';
import type { NavGroup } from '../nav';
import { color, font, type } from '../theme';

/** Items waiting for the signed-in user, keyed by route (only non-zero counts are present). */
export function useNavCounts(): Record<string, number> {
  return useApi<Record<string, number>>('/nav-counts', { refetchInterval: 60_000 }).data ?? {};
}

/** Everything waiting behind one sidebar entry. */
export const groupCount = (counts: Record<string, number>, group: NavGroup) => group.items.reduce((sum, i) => sum + (counts[i.route] ?? 0), 0);

export const countLabel = (n: number) => (n > 99 ? '99+' : String(n));

/** Small pill with a count; renders nothing for 0. */
export function CountBadge({ count }: { count?: number }) {
  if (!count) return null;
  return (
    <View
      style={{
        minWidth: 22,
        height: 22,
        paddingHorizontal: 6,
        borderRadius: 11,
        backgroundColor: color.danger,
        alignItems: 'center',
        justifyContent: 'center',
      }}
    >
      <Text style={[type.small, { color: '#FFFFFF', fontFamily: font.bold }]}>{countLabel(count)}</Text>
    </View>
  );
}
