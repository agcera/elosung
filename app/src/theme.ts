// Design tokens derived from the logo: brown field, green wordmark. Brown is the brand
// colour; green is an accent only (it fails contrast as text on white).

export const color = {
  brand: '#6F5420',
  brandDark: '#4F3B16',
  brandTint: '#F4EFE6',
  accent: '#2BFF88',
  accentInk: '#0B6B36',
  ink: '#1F1B16',
  text: '#3A342C',
  muted: '#6E665B',
  border: '#E3DDD3',
  surface: '#FFFFFF',
  canvas: '#FAF8F5',
  danger: '#B42318',
  dangerTint: '#FEF3F2',
  warning: '#B54708',
  warningTint: '#FFFAEB',
  success: '#067647',
  successTint: '#ECFDF3',
} as const;

export const space = { xs: 4, sm: 8, md: 12, lg: 16, xl: 24, xxl: 32 } as const;

export const radius = { sm: 4, md: 8, lg: 12 } as const;

export const type = {
  title: { fontSize: 22, lineHeight: 28, fontWeight: '700' as const },
  heading: { fontSize: 17, lineHeight: 24, fontWeight: '600' as const },
  body: { fontSize: 15, lineHeight: 22, fontWeight: '400' as const },
  label: { fontSize: 13, lineHeight: 18, fontWeight: '600' as const },
  small: { fontSize: 12, lineHeight: 16, fontWeight: '400' as const },
  figure: { fontSize: 24, lineHeight: 30, fontWeight: '700' as const, fontVariant: ['tabular-nums' as const] },
};

/** Minimum touch target on phones, per platform guidelines (44pt iOS / 48dp Android). */
export const touch = 48;
