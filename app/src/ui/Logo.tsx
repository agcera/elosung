import { Text, View } from 'react-native';
import Svg, { Circle, Line, Path, Rect } from 'react-native-svg';

import { color, font } from '../theme';

/**
 * Logo mark redrawn as vector from the owner's raster logo: the green S, the red bucket with
 * water drops, the shelf line and the lit bulb.
 */
export function LogoMark({ size = 40, inverse = false }: { size?: number; inverse?: boolean }) {
  const line = inverse ? color.onDark : '#1F1B16';
  return (
    <Svg width={size} height={size} viewBox="0 0 64 64" accessibilityLabel="E,Losung Ltd">
      <Path
        d="M30 8c-6-4-17-3-17 5 0 9 19 7 19 17 0 8-12 10-19 5"
        fill="none"
        stroke="#1F9D55"
        strokeWidth={5}
        strokeLinecap="round"
      />
      <Path d="M40 20h14l-2 12H42z" fill="#D92D20" stroke={line} strokeWidth={1} />
      <Circle cx={37} cy={10} r={1.3} fill="#5BA4D8" />
      <Circle cx={40} cy={14} r={1.3} fill="#5BA4D8" />
      <Circle cx={43} cy={9} r={1.3} fill="#5BA4D8" />
      <Line x1={6} y1={40} x2={58} y2={40} stroke={line} strokeWidth={2} />
      <Rect x={28} y={41} width={8} height={4} fill={inverse ? color.onDarkMuted : '#6E665B'} />
      <Path d="M32 45c-7 0-10 5-10 9 0 4 4 6 6 8h8c2-2 6-4 6-8 0-4-3-9-10-9z" fill="#FFE14D" stroke={line} strokeWidth={1} />
    </Svg>
  );
}

/** Mark plus wordmark, for headers and the sign-in screen. */
export function Logo({ size = 40, inverse = false }: { size?: number; inverse?: boolean }) {
  return (
    <View style={{ flexDirection: 'row', alignItems: 'center', gap: 10 }}>
      <LogoMark size={size} inverse={inverse} />
      <Text
        style={{
          fontSize: size * 0.5,
          fontFamily: font.displayHeavy,
          letterSpacing: 0.5,
          color: inverse ? color.logoGreen : color.brand,
        }}
      >
        E,LOSUNG LTD
      </Text>
    </View>
  );
}
