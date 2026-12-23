import { useRouter } from 'expo-router';
import { Pressable, ScrollView, Text, View } from 'react-native';

import { useUser } from '../auth/AuthProvider';
import { useI18n } from '../i18n';
import { navGroups, type RouteName } from '../nav';
import { color, font, space, type } from '../theme';
import { CountBadge, useNavCounts } from './NavCount';

/** Tabs between the screens that share one sidebar entry; nothing when the role has only one of them. */
export function GroupTabs({ route }: { route: RouteName }) {
  const { t } = useI18n();
  const user = useUser();
  const router = useRouter();
  const counts = useNavCounts();
  const items = navGroups(user.role).find((g) => g.items.some((i) => i.route === route))?.items ?? [];
  if (items.length < 2) return null;
  return (
    <ScrollView
      horizontal
      showsHorizontalScrollIndicator={false}
      accessibilityRole="tablist"
      style={{ flexGrow: 0, borderBottomWidth: 1, borderBottomColor: color.border }}
      contentContainerStyle={{ gap: space.xl }}
    >
      {items.map((item) => {
        const on = item.route === route;
        return (
          <Pressable
            key={item.route}
            accessibilityRole="tab"
            accessibilityState={{ selected: on }}
            onPress={() => router.navigate(item.href)}
            style={{ minHeight: 44, flexDirection: 'row', alignItems: 'center', gap: space.sm, borderBottomWidth: 3, borderBottomColor: on ? color.brand : 'transparent' }}
          >
            <Text style={[type.body, { color: on ? color.brandDark : color.muted, fontFamily: on ? font.bold : font.medium }]}>{item.label(t)}</Text>
            {counts[item.route] ? (
              <View>
                <CountBadge count={counts[item.route]} />
              </View>
            ) : null}
          </Pressable>
        );
      })}
    </ScrollView>
  );
}
