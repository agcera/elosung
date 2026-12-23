import { Platform } from 'react-native';

// Palette from the logo's own colours: pine green (the S), saffron (the bulb), coral (the bucket),
// sky (the drops). Saffron, coral and sky are decorative; they fail contrast as text on white.

export const color = {
  brand: '#0F6E4F',
  brandDark: '#0A3B2C',
  brandDeep: '#06261C',
  brandTint: '#E7F3EC',
  accent: '#F2B13A',
  accentSoft: '#FCEFD3',
  coral: '#E5533D',
  sky: '#5BA4D8',
  logoGreen: '#2BD27A',
  ink: '#0D1B16',
  text: '#2E3B35',
  muted: '#5E6B65',
  border: '#DCE5DF',
  surface: '#FFFFFF',
  canvas: '#F6F8F5',
  onDark: '#E9F2EC',
  onDarkMuted: '#A9C2B6',
  danger: '#B42318',
  dangerTint: '#FEF3F2',
  warning: '#B54708',
  warningTint: '#FFFAEB',
  success: '#067647',
  successTint: '#ECFDF3',
  /** Reserved for the main store, wherever its name is shown. */
  mainStore: '#1D5A87',
} as const;

/** Families registered in the root layout; until they load the system font is used. */
export const font = {
  display: 'BricolageGrotesque_700Bold',
  displayHeavy: 'BricolageGrotesque_800ExtraBold',
  body: 'PlusJakartaSans_400Regular',
  medium: 'PlusJakartaSans_500Medium',
  semibold: 'PlusJakartaSans_600SemiBold',
  bold: 'PlusJakartaSans_700Bold',
} as const;

export const space = { xs: 4, sm: 8, md: 12, lg: 16, xl: 24, xxl: 32 } as const;

export const radius = { sm: 6, md: 14, lg: 20 } as const;

export const type = {
  title: { fontFamily: font.displayHeavy, fontSize: 28, lineHeight: 34, letterSpacing: -0.6 },
  heading: { fontFamily: font.display, fontSize: 18, lineHeight: 24, letterSpacing: -0.2 },
  body: { fontFamily: font.body, fontSize: 15, lineHeight: 22 },
  label: { fontFamily: font.semibold, fontSize: 13, lineHeight: 18 },
  small: { fontFamily: font.body, fontSize: 12, lineHeight: 16 },
  figure: { fontFamily: font.display, fontSize: 24, lineHeight: 30, fontVariant: ['tabular-nums' as const] },
};

/** Soft resting elevation for cards. */
export const elevation = Platform.select({
  web: { boxShadow: '0 1px 2px rgba(13,27,22,0.04), 0 8px 24px -12px rgba(13,27,22,0.10)' } as object,
  default: { shadowColor: '#0D1B16', shadowOpacity: 0.06, shadowRadius: 12, shadowOffset: { width: 0, height: 4 }, elevation: 1 },
});

/** Minimum touch target on phones, per platform guidelines (44pt iOS / 48dp Android). */
export const touch = 48;

/** Height of inputs and pickers in forms and filter bars. */
export const control = Platform.OS === 'web' ? 44 : touch;
