import { useLocalSearchParams } from 'expo-router';

import { useI18n } from '../src/i18n';
import { SetPasswordForm } from '../src/ui/SetPasswordForm';

/** Target of the emailed activation link: `/activate?token=…`. */
export default function Activate() {
  const { token } = useLocalSearchParams<{ token?: string }>();
  const { t } = useI18n();
  return <SetPasswordForm token={token} endpoint="/auth/activate" title={t.auth.activateTitle} intro={t.auth.activateIntro} />;
}
