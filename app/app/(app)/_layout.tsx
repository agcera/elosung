import { Link, Redirect, Slot, usePathname, useRouter } from 'expo-router';
import { Tabs } from 'expo-router/js-tabs';
import { ActivityIndicator, Platform, Pressable, ScrollView, StyleSheet, Text, View } from 'react-native';
import { SafeAreaView } from 'react-native-safe-area-context';

import { useActivityReports } from '../../src/activity';
import { useAuth } from '../../src/auth/AuthProvider';
import { useI18n } from '../../src/i18n';
import { MORE, NAV, navGroups, phoneTabs, type NavGroup, type RouteName } from '../../src/nav';
import { QueryProvider } from '../../src/query';
import { color, font, space, type } from '../../src/theme';
import { Icon } from '../../src/ui/icons';
import { Centered } from '../../src/ui/kit';
import { useLayoutKind } from '../../src/ui/layout';
import { Logo, LogoMark } from '../../src/ui/Logo';
import { CountBadge, countLabel, groupCount, useNavCounts } from '../../src/ui/NavCount';

const ALL_ROUTES: RouteName[] = [...NAV.map((n) => n.route), MORE.route];

export default function AppLayout() {
  const auth = useAuth();
  if (auth.status === 'loading') {
    return (
      <Centered>
        <ActivityIndicator color={color.brand} />
      </Centered>
    );
  }
  if (auth.status === 'signedOut') return <Redirect href="/sign-in" />;
  return (
    <QueryProvider userId={auth.user.id}>
      <Shell />
    </QueryProvider>
  );
}

function Shell() {
  useActivityReports();
  const kind = useLayoutKind();
  return kind === 'phone' ? <PhoneTabs /> : <SidebarShell compact={kind === 'tablet'} />;
}

function PhoneTabs() {
  const { t } = useI18n();
  const auth = useAuth();
  const role = auth.status === 'signedIn' ? auth.user.role : 'CUSTOMER';
  const { tabs, more } = phoneTabs(role);
  const shown = more.length ? [...tabs, MORE] : tabs;
  const counts = useNavCounts();
  const countFor = (group: NavGroup) =>
    group.route === 'more' ? more.reduce((sum, g) => sum + groupCount(counts, g), 0) : groupCount(counts, group);
  const hidden = ALL_ROUTES.filter((r) => !shown.some((n) => n.route === r));
  return (
    <Tabs
      screenOptions={{
        headerShown: false,
        tabBarActiveTintColor: color.brand,
        tabBarInactiveTintColor: color.muted,
        tabBarStyle: { borderTopColor: color.border, ...(Platform.OS === 'web' ? { height: 60, paddingTop: 4, paddingBottom: 6 } : null) },
        tabBarLabelStyle: { fontFamily: font.semibold, fontSize: 11, lineHeight: 14 },
      }}
    >
      {shown.map((item) => (
        <Tabs.Screen
          key={item.route}
          name={item.route}
          options={{
            title: item.label(t),
            tabBarIcon: ({ color: c }) => <Icon name={item.icon} color={String(c)} />,
            tabBarBadge: countFor(item) ? countLabel(countFor(item)) : undefined,
            tabBarBadgeStyle: { backgroundColor: color.danger, color: '#FFFFFF' },
          }}
        />
      ))}
      {hidden.map((r) => (
        <Tabs.Screen key={r} name={r} options={{ href: null }} />
      ))}
    </Tabs>
  );
}

/** Tablet: icon rail with labels under icons. Desktop: full sidebar with labels beside icons. */
function SidebarShell({ compact }: { compact: boolean }) {
  const { t } = useI18n();
  const auth = useAuth();
  const pathname = usePathname();
  const router = useRouter();
  const counts = useNavCounts();
  if (auth.status !== 'signedIn') return null;
  const items = navGroups(auth.user.role);

  return (
    <View style={{ flex: 1, flexDirection: 'row', backgroundColor: color.canvas }}>
      <SafeAreaView
        edges={['top', 'bottom', 'left']}
        style={{
          width: compact ? 96 : 248,
          backgroundColor: color.surface,
          borderRightWidth: 1,
          borderRightColor: color.border,
        }}
      >
        <View style={{ padding: space.lg, paddingBottom: space.md, alignItems: compact ? 'center' : 'flex-start' }}>
          <Link href="/" asChild>
            <Pressable accessibilityRole="link" accessibilityLabel={t.site.home}>
              {compact ? <LogoMark size={36} /> : <Logo size={30} />}
            </Pressable>
          </Link>
        </View>
        <ScrollView accessibilityRole="menu" contentContainerStyle={{ gap: space.xs, paddingHorizontal: compact ? space.xs : space.sm, paddingBottom: space.lg }}>
          {items.map((item) => {
            const active = item.items.some((n) => pathname === n.href || pathname.startsWith(`${n.href}/`));
            const count = groupCount(counts, item);
            const tint = active ? color.brand : color.muted;
            return (
              <Pressable
                  key={item.route}
                  onPress={() => router.navigate(item.href)}
                  accessibilityRole="menuitem"
                  accessibilityState={{ selected: active }}
                  style={(state) => ({
                    flexDirection: compact ? 'column' : 'row',
                    alignItems: 'center',
                    gap: compact ? space.xs : space.md,
                    paddingVertical: compact ? space.sm : 10,
                    paddingHorizontal: compact ? 2 : space.md,
                    borderRadius: 12,
                    backgroundColor: state.pressed || (state as { hovered?: boolean }).hovered ? color.canvas : 'transparent',
                    ...navMotion,
                  })}
                >
                  {active ? <View style={navStyles.activeTint} /> : null}
                  {active && !compact ? <View style={{ position: 'absolute', left: 0, top: 10, bottom: 10, width: 3, borderRadius: 2, backgroundColor: color.brand }} /> : null}
                  <View>
                    <Icon name={item.icon} color={tint} />
                    {compact && count ? (
                      <View style={{ position: 'absolute', top: -8, right: -14 }}>
                        <CountBadge count={count} />
                      </View>
                    ) : null}
                  </View>
                  <Text
                    numberOfLines={2}
                    style={[
                      compact ? type.small : type.label,
                      { color: active ? color.brandDark : color.text, textAlign: compact ? 'center' : 'left', fontFamily: active ? font.bold : font.medium },
                      compact ? { fontSize: 11, lineHeight: 14 } : { flex: 1 },
                    ]}
                  >
                    {item.label(t)}
                  </Text>
                  {!compact ? <CountBadge count={count} /> : null}
                </Pressable>
            );
          })}
        </ScrollView>
      </SafeAreaView>
      <View style={{ flex: 1 }}>
        <Slot />
      </View>
    </View>
  );
}

const navMotion = Platform.OS === 'web' ? ({ transitionProperty: 'background-color', transitionDuration: '150ms' } as object) : {};

const navStyles = StyleSheet.create({
  // A layer of its own, so the previous entry's highlight goes the moment the new one starts to fade in.
  activeTint: {
    ...StyleSheet.absoluteFill,
    borderRadius: 12,
    backgroundColor: color.brandTint,
    ...(Platform.OS === 'web' ? ({ animationKeyframes: { from: { opacity: 0 }, to: { opacity: 1 } }, animationDuration: '150ms' } as object) : null),
  },
});
