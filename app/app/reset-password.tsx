import { Link, useLocalSearchParams } from 'expo-router';
import { useState } from 'react';
import { Text } from 'react-native';

import { api } from '../src/api/client';
import { useI18n } from '../src/i18n';
import { color, type } from '../src/theme';
import { AuthCard } from '../src/ui/AuthCard';
import { Banner, Button, Field } from '../src/ui/kit';
import { SetPasswordForm } from '../src/ui/SetPasswordForm';

/** Without a token: ask for a reset email. With `?token=…` (the emailed link): set a new password. */
export default function ResetPassword() {
  const { token } = useLocalSearchParams<{ token?: string }>();
  const { t } = useI18n();
  const [email, setEmail] = useState('');
  const [sent, setSent] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  if (token) {
    return <SetPasswordForm token={token} endpoint="/auth/password-reset/confirm" title={t.auth.resetTitle} intro={t.auth.activateIntro} />;
  }

  async function submit() {
    setBusy(true);
    setError(null);
    try {
      await api('/auth/password-reset/request', { method: 'POST', json: { email: email.trim() } });
      setSent(true);
    } catch {
      setError(t.common.error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <AuthCard title={t.auth.resetTitle} intro={sent ? undefined : t.auth.resetIntro}>
      {sent ? <Banner tone="success">{t.auth.resetSent}</Banner> : null}
      {error ? <Banner tone="danger">{error}</Banner> : null}
      {!sent ? (
        <>
          <Field
            label={t.auth.email}
            value={email}
            onChangeText={setEmail}
            autoCapitalize="none"
            keyboardType="email-address"
            autoComplete="email"
            textContentType="emailAddress"
            onSubmitEditing={submit}
          />
          <Button label={t.auth.sendLink} onPress={submit} busy={busy} disabled={!email.includes('@')} />
        </>
      ) : null}
      <Link href="/sign-in" style={[type.label, { color: color.brand, textAlign: 'center' }]}>
        <Text>{t.auth.backToSignIn}</Text>
      </Link>
    </AuthCard>
  );
}
