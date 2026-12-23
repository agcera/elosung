import { createElement } from 'react';

import { color, control, font, radius, space, type } from '../theme';
import type { DateInputProps } from './DateInput.types';

/** The browser's own date control, limited to `min`..`max` (YYYY-MM-DD). */
export function DateInput({ label, value, onChange, min, max, invalid }: DateInputProps) {
  return createElement('input', {
    type: 'date',
    'aria-label': label,
    'aria-invalid': invalid || undefined,
    value,
    min,
    max,
    onChange: (e: { target: { value: string } }) => onChange(e.target.value),
    style: {
      minHeight: control,
      boxSizing: 'border-box',
      width: '100%',
      borderWidth: 1,
      borderStyle: 'solid',
      borderColor: invalid ? color.danger : color.border,
      borderRadius: radius.md,
      paddingLeft: space.md,
      paddingRight: space.md,
      backgroundColor: color.surface,
      color: color.ink,
      fontSize: type.body.fontSize,
      fontFamily: font.body,
    },
  });
}
