import { useState } from 'react';
import { Text, View } from 'react-native';

import { generatePassphrase, strength } from '../auth/password';
import { useI18n } from '../i18n';
import { color, space, type } from '../theme';
import { Button, Field } from './kit';

/** New-password + confirmation with the optional passphrase suggestion and a strength hint. */
export function PasswordFields({
  value,
  onChange,
  confirm,
  onConfirm,
  error,
}: {
  value: string;
  onChange: (v: string) => void;
  confirm: string;
  onConfirm: (v: string) => void;
  error?: string | null;
}) {
  const { t } = useI18n();
  const [visible, setVisible] = useState(false);
  const s = strength(value);
  const tone = { weak: color.danger, fair: color.warning, good: color.success, strong: color.success }[s];

  return (
    <View style={{ gap: space.md }}>
      <Field
        label={t.auth.newPassword}
        value={value}
        onChangeText={onChange}
        password
        shown={visible}
        onShownChange={setVisible}
        autoCapitalize="none"
        autoComplete="new-password"
        textContentType="newPassword"
        error={error}
      />
      {value ? (
        <Text style={[type.small, { color: tone }]} accessibilityLiveRegion="polite">
          {t.auth.strength[s]}
        </Text>
      ) : null}
      <Field
        label={t.auth.confirmPassword}
        value={confirm}
        onChangeText={onConfirm}
        password
        shown={visible}
        onShownChange={setVisible}
        autoCapitalize="none"
        autoComplete="new-password"
        textContentType="newPassword"
      />
      <View style={{ gap: space.xs }}>
        <Button
          variant="secondary"
          label={t.auth.suggest}
          onPress={() => {
            const p = generatePassphrase();
            onChange(p);
            onConfirm(p);
            setVisible(true);
          }}
        />
        <Text style={[type.small, { color: color.muted }]}>{t.auth.suggestHint}</Text>
      </View>
    </View>
  );
}
