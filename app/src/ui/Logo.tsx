import { Image, Text, View } from 'react-native';

import logo from '../../assets/logo.png';
import { color, font } from '../theme';

/** The company logo; `inverse` puts it on a white tile, because its black lines vanish on dark backgrounds. */
export function LogoMark({ size = 40, inverse = false }: { size?: number; inverse?: boolean }) {
  const image = inverse ? size * 0.84 : size;
  return (
    <View
      style={[
        { width: size, height: size, alignItems: 'center', justifyContent: 'center' },
        inverse ? { backgroundColor: '#FFFFFF', borderRadius: size * 0.22 } : null,
      ]}
    >
      <Image source={logo} accessibilityLabel="E,Losung Ltd" resizeMode="contain" style={{ width: image, height: image }} />
    </View>
  );
}

/** Mark plus wordmark, for headers and the sign-in screen. */
export function Logo({ size = 40, inverse = false }: { size?: number; inverse?: boolean }) {
  return (
    <View style={{ flexDirection: 'row', alignItems: 'center', gap: 10 }}>
      <LogoMark size={size} inverse={inverse} />
      <Text
        style={{
          fontSize: size * 0.44,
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
