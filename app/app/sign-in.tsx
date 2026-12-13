import { Link, Redirect } from 'expo-router';
import { useRef, useState } from 'react';
import { Text } from 'react-native';

import { ApiError } from '../src/api/client';
import { useAuth } from '../src/auth/AuthProvider';
import { useI18n } from '../src/i18n';
import { color, type } from '../src/theme';
import { AuthCard } from '../src/ui/AuthCard';
import { Banner, Button, Field, type TextInputRef } from '../src/ui/kit';

export default function SignIn() {
  const auth = useAuth();
  const { t } = useI18n();
  const [identifier, setIdentifier] = useState('');
  const [password, setPassword] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const passwordRef = useRef<TextInputRef>(null);

  if (auth.status === 'signedIn') return <Redirect href="/dashboard" />;

  async function submit() {
    if (!identifier.trim() || !password) return;
    setBusy(true);
    setError(null);
    try {
      await auth.signIn(identifier.trim(), password);
    } catch (e) {
      const code = e instanceof ApiError ? e.code : '';
      setError(
        code === 'invalid_credentials' ? t.auth.invalid : code === 'rate_limited' ? t.auth.rateLimited : t.common.error,
      );
    } finally {
      setBusy(false);
    }
  }

  return (
    <AuthCard title={t.auth.signInTitle}>
      {error ? <Banner tone="danger">{error}</Banner> : null}
      <Field
        label={t.auth.identifier}
        value={identifier}
        onChangeText={setIdentifier}
        autoCapitalize="none"
        autoCorrect={false}
        autoComplete="username"
        textContentType="username"
        returnKeyType="next"
        onSubmitEditing={() => passwordRef.current?.focus()}
      />
      <Field
        ref={passwordRef}
        label={t.auth.password}
        value={password}
        onChangeText={setPassword}
        secureTextEntry
        autoComplete="current-password"
        textContentType="password"
        returnKeyType="go"
        onSubmitEditing={submit}
      />
      <Button label={t.auth.signIn} onPress={submit} busy={busy} disabled={!identifier.trim() || !password} />
      <Link href="/reset-password" style={[type.label, { color: color.brand, textAlign: 'center' }]}>
        <Text>{t.auth.forgot}</Text>
      </Link>
      <Link href="/" style={[type.label, { color: color.muted, textAlign: 'center' }]}>
        <Text>‹ {t.site.backToWebsite}</Text>
      </Link>
    </AuthCard>
  );
}
