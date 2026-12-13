import { Stack } from 'expo-router';
import type { ReactNode } from 'react';

import { useUser } from '../auth/AuthProvider';
import { useI18n } from '../i18n';
import { NAV, type RouteName } from '../nav';
import { Banner, Screen } from './kit';

/** Renders children only for roles the navigation grants this route; the API enforces the same rule. */
export function RoleGate({ route, children }: { route: RouteName; children: ReactNode }) {
  const { t } = useI18n();
  const user = useUser();
  const item = NAV.find((n) => n.route === route);
  if (item && !item.roles.includes(user.role)) {
    return (
      <Screen title={item.label(t)}>
        <Banner tone="danger">{t.errors.forbidden}</Banner>
      </Screen>
    );
  }
  return <>{children}</>;
}

/** Layout for a section folder (list, detail and form screens). */
export function SectionStack({ route }: { route: RouteName }) {
  return (
    <RoleGate route={route}>
      <Stack screenOptions={{ headerShown: false }} />
    </RoleGate>
  );
}
