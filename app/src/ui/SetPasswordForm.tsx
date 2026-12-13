import { Link } from 'expo-router';
import { useEffect, useState } from 'react';
import { Text } from 'react-native';

import { api, ApiError } from '../api/client';
import { useI18n } from '../i18n';
import { color, type } from '../theme';
import { AuthCard } from './AuthCard';
import { Banner, Button, Field } from './kit';
import { PasswordFields } from './PasswordFields';

/** Shared by activation and password-reset links: both post `{ token, password }`. */
export function SetPasswordForm({
  token,
  endpoint,
  title,
  intro,
}: {
  token?: string;
  endpoint: '/auth/activate' | '/auth/password-reset/confirm';
  title: string;
  intro: string;
}) {
  const { t } = useI18n();
  const [password, setPassword] = useState('');
  const [confirm, setConfirm] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [fieldError, setFieldError] = useState<string | null>(null);
  const [done, setDone] = useState(false);
  const [busy, setBusy] = useState(false);
  const [account, setAccount] = useState<string | null>(null);

  useEffect(() => {
    if (!token) return;
    let live = true;
    const purpose = endpoint === '/auth/activate' ? 'activate' : 'reset';
    api<{ account: string }>('/auth/link-account', { method: 'POST', json: { token, purpose } })
      .then((r) => live && setAccount(r.account))
      .catch((e) => live && e instanceof ApiError && e.code === 'token_invalid' && setError(t.auth.linkInvalid));
    return () => {
      live = false;
    };
  }, [token, endpoint, t]);

  async function submit() {
    setError(null);
    if ([...password].length < 10 || !password.trim()) return setFieldError(t.auth.tooShort);
    if ([...password].length > 128) return setFieldError(t.auth.tooLong);
    if (password !== confirm) return setFieldError(t.auth.mismatch);
    setFieldError(null);
    setBusy(true);
    try {
      await api(endpoint, { method: 'POST', json: { token, password } });
      setDone(true);
    } catch (e) {
      const code = e instanceof ApiError ? e.code : '';
      if (code === 'password_too_short' || code === 'password_blank') setFieldError(t.auth.tooShort);
      else if (code === 'password_too_long') setFieldError(t.auth.tooLong);
      else if (code === 'token_invalid') setError(t.auth.linkInvalid);
      else if (code === 'rate_limited') setError(t.auth.rateLimited);
      else setError(t.common.error);
    } finally {
      setBusy(false);
    }
  }

  const back = (
    <Link href="/sign-in" style={[type.label, { color: color.brand, textAlign: 'center' }]}>
      <Text>{t.auth.backToSignIn}</Text>
    </Link>
  );

  if (!token) {
    return (
      <AuthCard title={title}>
        <Banner tone="danger">{t.auth.linkInvalid}</Banner>
        {back}
      </AuthCard>
    );
  }
  if (done) {
    return (
      <AuthCard title={title}>
        <Banner tone="success">{t.auth.done}</Banner>
        {back}
      </AuthCard>
    );
  }
  return (
    <AuthCard title={title} intro={intro}>
      {error ? <Banner tone="danger">{error}</Banner> : null}
      {account ? (
        <Field
          label={t.auth.account}
          value={account}
          editable={false}
          autoComplete="username"
          textContentType="username"
        />
      ) : null}
      <PasswordFields value={password} onChange={setPassword} confirm={confirm} onConfirm={setConfirm} error={fieldError} />
      <Button label={t.auth.setPassword} onPress={submit} busy={busy} disabled={!password || !confirm} />
      {back}
    </AuthCard>
  );
}
