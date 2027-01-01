import { useRouter } from 'expo-router';
import { View } from 'react-native';

import { useAuth } from '../src/auth/AuthProvider';
import { useI18n } from '../src/i18n';
import { PublicShell } from '../src/public/PublicShell';
import { PageHero, PillButton } from '../src/public/ui';
import { space } from '../src/theme';

/** Any address that matches no screen. */
export default function NotFound() {
  const { t } = useI18n();
  const auth = useAuth();
  const router = useRouter();
  return (
    <PublicShell>
      <PageHero fill eyebrow={t.notFound.eyebrow} title={t.notFound.title} intro={t.notFound.text} icons={['pin', 'search', 'products']}>
        <View style={{ flexDirection: 'row', flexWrap: 'wrap', gap: space.md }}>
          {auth.status === 'signedIn' ? (
            <PillButton tone="accent" icon="arrowRight" label={t.nav.dashboard} onPress={() => router.replace('/dashboard')} />
          ) : (
            <PillButton tone="accent" icon="arrowRight" label={t.notFound.home} onPress={() => router.replace('/')} />
          )}
          <PillButton tone="ghost" label={t.site.browseProducts} onPress={() => router.replace('/catalogue')} />
        </View>
      </PageHero>
    </PublicShell>
  );
}
