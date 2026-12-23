import { useState } from 'react';
import { ActivityIndicator, Pressable, Text, View } from 'react-native';

import { api } from '../../src/api/client';
import { useAction, useApi } from '../../src/api/hooks';
import type { BusinessSettings } from '../../src/api/types';
import { useAuth, useUser } from '../../src/auth/AuthProvider';
import { useI18n, type Language } from '../../src/i18n';
import { color, radius, space, touch, type } from '../../src/theme';
import { ActionError, Check, ErrorRetry } from '../../src/ui/data';
import { GroupTabs } from '../../src/ui/GroupTabs';
import { Banner, Button, Card, Field, FieldRow, Screen } from '../../src/ui/kit';

const LANGUAGES: { code: Language; name: string }[] = [
  { code: 'en', name: 'English' },
  { code: 'rw', name: 'Kinyarwanda' },
];

export default function Settings() {
  const { t, lang, setLang } = useI18n();
  const user = useUser();
  const { signOut } = useAuth();
  const [error, setError] = useState(false);

  async function choose(code: Language) {
    const previous = lang;
    setLang(code);
    setError(false);
    try {
      await api('/auth/me/preferences', { method: 'PUT', json: { preferred_language: code } });
    } catch {
      setLang(previous);
      setError(true);
    }
  }

  return (
    <Screen title={t.settings.title}>
      <GroupTabs route="settings" />
      <Card style={{ gap: space.md, maxWidth: 860 }}>
        <Text style={[type.heading, { color: color.ink }]}>{t.settings.language}</Text>
        {error ? <Banner tone="danger">{t.common.error}</Banner> : null}
        <View accessibilityRole="radiogroup" style={{ flexDirection: 'row', gap: space.sm }}>
          {LANGUAGES.map((l) => {
            const selected = l.code === lang;
            return (
              <Pressable
                key={l.code}
                accessibilityRole="radio"
                accessibilityState={{ checked: selected }}
                onPress={() => choose(l.code)}
                style={{
                  flex: 1,
                  minHeight: touch,
                  alignItems: 'center',
                  justifyContent: 'center',
                  borderRadius: radius.md,
                  borderWidth: 1,
                  borderColor: selected ? color.brand : color.border,
                  backgroundColor: selected ? color.brandTint : color.surface,
                }}
              >
                <Text style={[type.label, { color: selected ? color.brandDark : color.text }]}>{l.name}</Text>
              </Pressable>
            );
          })}
        </View>
      </Card>
      <Card style={{ gap: space.sm, maxWidth: 860 }}>
        <Text style={[type.heading, { color: color.ink }]}>{t.settings.account}</Text>
        <Text style={[type.body, { color: color.text }]}>{user.full_name}</Text>
        <Text style={[type.small, { color: color.muted }]}>
          {[user.email ?? user.username, t.roles[user.role]].filter(Boolean).join(' · ')}
        </Text>
        <View style={{ marginTop: space.sm, alignSelf: 'flex-start' }}>
          <Button variant="secondary" label={t.common.signOut} onPress={signOut} />
        </View>
      </Card>
      {user.role === 'ADMIN' ? <Business /> : null}
    </Screen>
  );
}

function Business() {
  const settings = useApi<BusinessSettings>('/settings');
  if (!settings.data) {
    return (
      <Card style={{ maxWidth: 860 }}>
        {settings.isError ? <ErrorRetry error={settings.error} onRetry={() => settings.refetch()} /> : <ActivityIndicator color={color.brand} />}
      </Card>
    );
  }
  return <BusinessForm initial={settings.data} />;
}

function BusinessForm({ initial }: { initial: BusinessSettings }) {
  const { t } = useI18n();
  const [f, setF] = useState({ ...initial, proforma_validity_days: String(initial.proforma_validity_days) });
  const [saved, setSaved] = useState(false);
  const save = useAction<BusinessSettings>('PUT', '/settings');
  const set = <K extends keyof typeof f>(k: K) => (v: (typeof f)[K]) => {
    setSaved(false);
    setF((x) => ({ ...x, [k]: v }));
  };
  const days = Number(f.proforma_validity_days);
  const daysError = Number.isInteger(days) && days >= 1 && days <= 365 ? null : t.businessSettings.validityRange;
  const submit = () => {
    if (daysError) return;
    save.mutate({ ...f, proforma_validity_days: days }, { onSuccess: () => setSaved(true) });
  };
  const s = t.businessSettings;
  return (
    <Card style={{ gap: space.md, maxWidth: 860 }}>
      <Text style={[type.heading, { color: color.ink }]}>{s.title}</Text>
      <Text style={[type.small, { color: color.muted }]}>{s.intro}</Text>
      <Field
        label={s.validity}
        hint={s.validityHint}
        value={f.proforma_validity_days}
        onChangeText={set('proforma_validity_days')}
        keyboardType="number-pad"
        error={daysError}
      />
      <Text style={[type.label, { color: color.ink, marginTop: space.sm }]}>{s.website}</Text>
      <FieldRow min={300}>
        <Field label={s.phone} value={f.company_phone} onChangeText={set('company_phone')} keyboardType="phone-pad" />
        <Field label={s.email} hint={s.emailHint} value={f.company_email} onChangeText={set('company_email')} keyboardType="email-address" autoCapitalize="none" />
        <Field label={s.address} value={f.company_address} onChangeText={set('company_address')} />
        <Field label={s.hours} value={f.company_hours} onChangeText={set('company_hours')} />
        <Field label={s.taglineEn} value={f.tagline_en} onChangeText={set('tagline_en')} />
        <Field label={s.taglineRw} value={f.tagline_rw} onChangeText={set('tagline_rw')} />
        <Field label={s.aboutEn} value={f.about_en} onChangeText={set('about_en')} multiline numberOfLines={4} />
        <Field label={s.aboutRw} value={f.about_rw} onChangeText={set('about_rw')} multiline numberOfLines={4} />
      </FieldRow>
      <Check label={s.showPrices} value={f.show_prices} onChange={set('show_prices')} />
      <ActionError error={save.error} />
      {saved ? <Banner tone="success">{s.saved}</Banner> : null}
      <View style={{ alignSelf: 'flex-start' }}>
        <Button label={t.common.save} busy={save.isPending} onPress={submit} />
      </View>
    </Card>
  );
}
