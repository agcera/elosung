import { useEffect, useRef, useState, type ReactNode } from 'react';
import type React from 'react';
import { AccessibilityInfo, Animated, Easing, Platform, View, type LayoutChangeEvent, type StyleProp, type ViewStyle } from 'react-native';

const native = Platform.OS !== 'web';

export function useReducedMotion(): boolean {
  const [reduced, setReduced] = useState(false);
  useEffect(() => {
    let alive = true;
    AccessibilityInfo.isReduceMotionEnabled().then((v) => alive && setReduced(v));
    const sub = AccessibilityInfo.addEventListener('reduceMotionChanged', setReduced);
    return () => {
      alive = false;
      sub.remove();
    };
  }, []);
  return reduced;
}

/** True once the element first enters the viewport (web); immediately on native, where pages are short. */
function useSeen(ref: React.RefObject<unknown>): boolean {
  const [seen, setSeen] = useState(native);
  useEffect(() => {
    if (native || seen) return;
    const node = ref.current as unknown as Element | null;
    if (!node || typeof IntersectionObserver === 'undefined') {
      setSeen(true);
      return;
    }
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          setSeen(true);
          io.disconnect();
        }
      },
      { rootMargin: '0px 0px -8% 0px' },
    );
    io.observe(node);
    return () => io.disconnect();
  }, [ref, seen]);
  return seen;
}

/** Fades and lifts its children in when they scroll into view. */
export function Reveal({ children, delay = 0, distance = 24, style }: { children: ReactNode; delay?: number; distance?: number; style?: StyleProp<ViewStyle> }) {
  const ref = useRef<React.ComponentRef<typeof Animated.View>>(null);
  const reduced = useReducedMotion();
  const seen = useSeen(ref);
  const v = useState(() => new Animated.Value(0))[0];
  useEffect(() => {
    if (!seen) return;
    if (reduced) {
      v.setValue(1);
      return;
    }
    Animated.timing(v, { toValue: 1, duration: 700, delay, easing: Easing.out(Easing.cubic), useNativeDriver: native }).start();
  }, [seen, reduced, delay, v]);
  return (
    <Animated.View
      ref={ref}
      style={[style, { opacity: v, transform: [{ translateY: v.interpolate({ inputRange: [0, 1], outputRange: [distance, 0] }) }] }]}
    >
      {children}
    </Animated.View>
  );
}

/** Slow up-and-down drift, for decorative cards. */
export function Float({ children, amplitude = 8, period = 5200, offset = 0, style }: { children: ReactNode; amplitude?: number; period?: number; offset?: number; style?: StyleProp<ViewStyle> }) {
  const reduced = useReducedMotion();
  const v = useState(() => new Animated.Value(0))[0];
  useEffect(() => {
    if (reduced) return;
    const half = period / 2;
    const loop = Animated.loop(
      Animated.sequence([
        Animated.timing(v, { toValue: 1, duration: half, delay: offset, easing: Easing.inOut(Easing.sin), useNativeDriver: native }),
        Animated.timing(v, { toValue: 0, duration: half, easing: Easing.inOut(Easing.sin), useNativeDriver: native }),
      ]),
    );
    loop.start();
    return () => loop.stop();
  }, [reduced, period, offset, v]);
  return <Animated.View style={[style, { transform: [{ translateY: v.interpolate({ inputRange: [0, 1], outputRange: [0, -amplitude] }) }] }]}>{children}</Animated.View>;
}

/** Endless horizontal ticker; the content is rendered twice so the loop is seamless. */
export function Marquee({ children, speed = 40 }: { children: ReactNode; speed?: number }) {
  const reduced = useReducedMotion();
  const [width, setWidth] = useState(0);
  const x = useState(() => new Animated.Value(0))[0];
  useEffect(() => {
    if (!width || reduced) return;
    x.setValue(0);
    const loop = Animated.loop(Animated.timing(x, { toValue: -width, duration: (width / speed) * 1000, easing: Easing.linear, useNativeDriver: native }));
    loop.start();
    return () => loop.stop();
  }, [width, reduced, speed, x]);
  const onLayout = (e: LayoutChangeEvent) => setWidth(e.nativeEvent.layout.width);
  return (
    <View style={{ overflow: 'hidden' }}>
      <Animated.View style={{ flexDirection: 'row', transform: [{ translateX: x }] }}>
        <View onLayout={onLayout} style={{ flexDirection: 'row' }}>
          {children}
        </View>
        <View style={{ flexDirection: 'row' }} aria-hidden>
          {children}
        </View>
      </Animated.View>
    </View>
  );
}
