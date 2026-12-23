import DateTimePicker, { DateTimePickerAndroid } from '@react-native-community/datetimepicker';
import { Platform, Pressable, Text, View } from 'react-native';

import { useI18n } from '../i18n';
import { color, control, radius, space, type } from '../theme';
import type { DateInputProps } from './DateInput.types';

const toDate = (s: string | undefined) => {
  if (!s) return undefined;
  const [y, m, d] = s.split('-').map(Number);
  return new Date(y, m - 1, d);
};
const toText = (d: Date) =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

/** The platform date picker, limited to `min`..`max` (YYYY-MM-DD). */
export function DateInput({ label, value, onChange, min, max, invalid }: DateInputProps) {
  const { t } = useI18n();
  const current = toDate(value) ?? new Date();
  const limits = { minimumDate: toDate(min), maximumDate: toDate(max) };
  if (Platform.OS === 'ios') {
    return (
      <View style={{ alignItems: 'flex-start' }}>
        <DateTimePicker
          accessibilityLabel={label}
          mode="date"
          display="compact"
          value={current}
          {...limits}
          onChange={(_, d) => d && onChange(toText(d))}
        />
      </View>
    );
  }
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityHint={value || undefined}
      onPress={() =>
        DateTimePickerAndroid.open({
          mode: 'date',
          value: current,
          ...limits,
          onChange: (e, d) => e.type === 'set' && d && onChange(toText(d)),
        })
      }
      style={{
        minHeight: control,
        borderWidth: 1,
        borderColor: invalid ? color.danger : color.border,
        borderRadius: radius.md,
        paddingHorizontal: space.md,
        justifyContent: 'center',
        backgroundColor: color.surface,
      }}
    >
      <Text style={[type.body, { color: value ? color.ink : color.muted }]}>{value || t.common.choose}</Text>
    </Pressable>
  );
}
