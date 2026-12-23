import { useRouter } from 'expo-router';
import { Pressable, Text, View } from 'react-native';

import { useUser } from '../../src/auth/AuthProvider';
import { useI18n } from '../../src/i18n';
import { phoneTabs } from '../../src/nav';
import { color, radius, space, touch, type } from '../../src/theme';
import { Icon } from '../../src/ui/icons';
import { Screen } from '../../src/ui/kit';
import { CountBadge, groupCount, useNavCounts } from '../../src/ui/NavCount';

/** Phone only: the sections that do not fit in the tab bar. */
export default function MoreScreen() {
  const { t } = useI18n();
  const user = useUser();
  const router = useRouter();
  const { more } = phoneTabs(user.role);
  const counts = useNavCounts();
  return (
    <Screen title={t.nav.more}>
      <View style={{ borderRadius: radius.md, borderWidth: 1, borderColor: color.border, overflow: 'hidden', backgroundColor: color.surface }}>
        {more.map((item) => (
          <Pressable
            key={item.route}
            accessibilityRole="button"
            onPress={() => router.navigate(item.href)}
            style={({ pressed }) => ({
              flexDirection: 'row',
              alignItems: 'center',
              gap: space.md,
              minHeight: touch + 8,
              paddingHorizontal: space.lg,
              borderBottomWidth: 1,
              borderBottomColor: color.border,
              backgroundColor: pressed ? color.canvas : color.surface,
            })}
          >
            <Icon name={item.icon} color={color.brand} />
            <Text style={[type.body, { color: color.ink, flex: 1 }]}>{item.label(t)}</Text>
            <CountBadge count={groupCount(counts, item)} />
            <Text style={[type.body, { color: color.muted }]}>›</Text>
          </Pressable>
        ))}
      </View>
    </Screen>
  );
}
