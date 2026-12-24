import { useId } from 'react';
import { StyleSheet, View } from 'react-native';
import Svg, { Circle, Defs, LinearGradient, Pattern, RadialGradient, Rect, Stop } from 'react-native-svg';

import { color } from '../theme';

/** Unique per mounted copy: screens under the current one stay in the page, and url(#id) finds the first match, hidden or not. */
export const useSvgId = () => useId().replace(/\W/g, '');

/** Deep pine field with soft saffron and green glows and a faint dot grid, for dark bands. */
export function GlowBackdrop() {
  const id = useSvgId();
  return (
    <View style={[StyleSheet.absoluteFill, { backgroundColor: color.brandDark }]} pointerEvents="none">
      <Svg width="100%" height="100%" viewBox="0 0 1200 800" preserveAspectRatio="xMidYMid slice">
        <Defs>
          <LinearGradient id={`${id}-base`} x1="0" y1="0" x2="1" y2="1">
            <Stop offset="0" stopColor={color.brandDeep} />
            <Stop offset="0.55" stopColor={color.brandDark} />
            <Stop offset="1" stopColor="#0B4A37" />
          </LinearGradient>
          <RadialGradient id={`${id}-sun`} cx="0.5" cy="0.5" r="0.5">
            <Stop offset="0" stopColor={color.accent} stopOpacity="0.38" />
            <Stop offset="1" stopColor={color.accent} stopOpacity="0" />
          </RadialGradient>
          <RadialGradient id={`${id}-leaf`} cx="0.5" cy="0.5" r="0.5">
            <Stop offset="0" stopColor={color.logoGreen} stopOpacity="0.32" />
            <Stop offset="1" stopColor={color.logoGreen} stopOpacity="0" />
          </RadialGradient>
          <Pattern id={`${id}-dots`} width="28" height="28" patternUnits="userSpaceOnUse">
            <Circle cx="2" cy="2" r="1.3" fill="#FFFFFF" fillOpacity="0.09" />
          </Pattern>
        </Defs>
        <Rect width="1200" height="800" fill={`url(#${id}-base)`} />
        <Rect width="1200" height="800" fill={`url(#${id}-dots)`} />
        <Circle cx="1020" cy="140" r="420" fill={`url(#${id}-sun)`} />
        <Circle cx="120" cy="760" r="460" fill={`url(#${id}-leaf)`} />
      </Svg>
    </View>
  );
}

/** Very light mint wash with one saffron glow, for light bands that need some depth. */
export function SoftBackdrop() {
  const id = useSvgId();
  return (
    <View style={StyleSheet.absoluteFill} pointerEvents="none">
      <Svg width="100%" height="100%" viewBox="0 0 1200 800" preserveAspectRatio="xMidYMid slice">
        <Defs>
          <LinearGradient id={`${id}-base`} x1="0" y1="0" x2="0" y2="1">
            <Stop offset="0" stopColor={color.canvas} />
            <Stop offset="1" stopColor={color.brandTint} />
          </LinearGradient>
          <RadialGradient id={`${id}-sun`} cx="0.5" cy="0.5" r="0.5">
            <Stop offset="0" stopColor={color.accent} stopOpacity="0.22" />
            <Stop offset="1" stopColor={color.accent} stopOpacity="0" />
          </RadialGradient>
        </Defs>
        <Rect width="1200" height="800" fill={`url(#${id}-base)`} />
        <Circle cx="1100" cy="700" r="380" fill={`url(#${id}-sun)`} />
      </Svg>
    </View>
  );
}
