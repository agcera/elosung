import { Redirect, Slot, usePathname, useRouter } from 'expo-router';
import { Tabs } from 'expo-router/js-tabs';
import { ActivityIndicator, Pressable, ScrollView, Text, View } from 'react-native';
import { SafeAreaView } from 'react-native-safe-area-context';

import { useAuth } from '../../src/auth/AuthProvider';
import { useI18n } from '../../src/i18n';
import { MORE, NAV, navFor, phoneTabs, type RouteName } from '../../src/nav';
import { QueryProvider } from '../../src/query';
import { color, space, type } from '../../src/theme';
import { Icon } from '../../src/ui/icons';
import { Centered } from '../../src/ui/kit';
import { useLayoutKind } from '../../src/ui/layout';
import { Logo, LogoMark } from '../../src/ui/Logo';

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
  const kind = useLayoutKind();
  return kind === 'phone' ? <PhoneTabs /> : <SidebarShell compact={kind === 'tablet'} />;
}

function PhoneTabs() {
  const { t } = useI18n();
  const auth = useAuth();
  const role = auth.status === 'signedIn' ? auth.user.role : 'CUSTOMER';
  const { tabs, more } = phoneTabs(role);
  const shown = more.length ? [...tabs, MORE] : tabs;
  const hidden = ALL_ROUTES.filter((r) => !shown.some((n) => n.route === r));
  return (
    <Tabs
      screenOptions={{
        headerShown: false,
        tabBarActiveTintColor: color.brand,
        tabBarInactiveTintColor: color.muted,
        tabBarStyle: { borderTopColor: color.border },
      }}
    >
      {shown.map((item) => (
        <Tabs.Screen
          key={item.route}
          name={item.route}
          options={{
            title: item.label(t),
            tabBarIcon: ({ color: c }) => <Icon name={item.icon} color={String(c)} />,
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
  if (auth.status !== 'signedIn') return null;
  const items = navFor(auth.user.role);

  return (
    <View style={{ flex: 1, flexDirection: 'row', backgroundColor: color.canvas }}>
      <SafeAreaView
        edges={['top', 'bottom', 'left']}
        style={{
          width: compact ? 120 : 248,
          backgroundColor: color.surface,
          borderRightWidth: 1,
          borderRightColor: color.border,
        }}
      >
        <View style={{ padding: space.lg, alignItems: compact ? 'center' : 'flex-start' }}>
          {compact ? <LogoMark size={36} /> : <Logo size={30} />}
        </View>
        <ScrollView accessibilityRole="menu" contentContainerStyle={{ gap: space.xs, paddingHorizontal: space.sm, paddingBottom: space.lg }}>
          {items.map((item) => {
            const active = pathname === item.href || pathname.startsWith(`${item.href}/`);
            const tint = active ? color.brand : color.muted;
            return (
              <Pressable
                  key={item.route}
                  onPress={() => router.navigate(item.href)}
                  accessibilityRole="menuitem"
                  accessibilityState={{ selected: active }}
                  style={({ pressed }) => ({
                    flexDirection: compact ? 'column' : 'row',
                    alignItems: 'center',
                    gap: compact ? space.xs : space.md,
                    paddingVertical: space.md,
                    paddingHorizontal: space.md,
                    borderRadius: 8,
                    backgroundColor: active ? color.brandTint : pressed ? color.canvas : 'transparent',
                  })}
                >
                  <Icon name={item.icon} color={tint} />
                  <Text
                    numberOfLines={2}
                    style={[compact ? type.small : type.label, { color: active ? color.brandDark : color.text, textAlign: compact ? 'center' : 'left' }]}
                  >
                    {item.label(t)}
                  </Text>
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
