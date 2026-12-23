import Svg, { Circle, Path, Rect } from 'react-native-svg';

export type IconName =
  | 'dashboard'
  | 'settings'
  | 'sales'
  | 'products'
  | 'stock'
  | 'transfers'
  | 'purchases'
  | 'suppliers'
  | 'customers'
  | 'payments'
  | 'expenses'
  | 'discounts'
  | 'reports'
  | 'users'
  | 'setup'
  | 'audit'
  | 'proformas'
  | 'more'
  | 'eye'
  | 'eyeOff'
  | 'store'
  | 'bolt'
  | 'briefcase'
  | 'arrowRight'
  | 'arrowLeft'
  | 'search'
  | 'send'
  | 'check'
  | 'phone'
  | 'mail'
  | 'pin'
  | 'clock'
  | 'chevronDown'
  | 'filter';

const GEAR =
  'M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z';

/** Line icons for navigation, controls and the public site. */
export function Icon({ name, size = 22, color }: { name: IconName; size?: number; color: string }) {
  const s = { stroke: color, strokeWidth: 1.8, fill: 'none', strokeLinecap: 'round' as const, strokeLinejoin: 'round' as const };
  return (
    <Svg width={size} height={size} viewBox="0 0 24 24">
      {shapes(name, s)}
    </Svg>
  );
}

function shapes(name: IconName, s: object) {
  switch (name) {
    case 'dashboard':
      return (
        <>
          <Rect x={3} y={3} width={7} height={9} rx={1.5} {...s} />
          <Rect x={14} y={3} width={7} height={5} rx={1.5} {...s} />
          <Rect x={14} y={12} width={7} height={9} rx={1.5} {...s} />
          <Rect x={3} y={16} width={7} height={5} rx={1.5} {...s} />
        </>
      );
    case 'settings':
      return (
        <>
          <Circle cx={12} cy={12} r={3} {...s} />
          <Path d={GEAR} {...s} />
        </>
      );
    case 'proformas':
      return <Path d="M7 3h7l5 5v13H7zM14 3v5h5M10 13h6M10 17h6" {...s} />;
    case 'sales':
      return <Path d="M6 3h12v18l-3-2-3 2-3-2-3 2zM9 8h6M9 12h6M9 16h3" {...s} />;
    case 'products':
      return <Path d="M3 7l9-4 9 4-9 4-9-4zM3 7v10l9 4 9-4V7M12 11v10" {...s} />;
    case 'stock':
      return <Path d="M12 3l9 5-9 5-9-5 9-5zM3 13l9 5 9-5M3 17.5l9 5 9-5" {...s} />;
    case 'transfers':
      return <Path d="M4 8h14l-4-4M20 16H6l4 4" {...s} />;
    case 'purchases':
      return (
        <>
          <Path d="M2 6h11v10H2zM13 9h4l4 4v3h-8" {...s} />
          <Circle cx={6} cy={18} r={2} {...s} />
          <Circle cx={17} cy={18} r={2} {...s} />
        </>
      );
    case 'suppliers':
      return <Path d="M3 21V8l6-4v4l6-4v4l6-4v17zM7 17h2M11 17h2M15 17h2" {...s} />;
    case 'customers':
      return (
        <>
          <Circle cx={9} cy={8} r={3.5} {...s} />
          <Path d="M2.5 20a6.5 6.5 0 0 1 13 0M16 4.5a3.5 3.5 0 0 1 0 7M18 14a6.5 6.5 0 0 1 3.5 6" {...s} />
        </>
      );
    case 'payments':
      return (
        <>
          <Rect x={2.5} y={6} width={19} height={12} rx={2} {...s} />
          <Circle cx={12} cy={12} r={2.5} {...s} />
          <Path d="M6 9.5v5M18 9.5v5" {...s} />
        </>
      );
    case 'expenses':
      return <Path d="M12 3v18M17 7H9.5a3 3 0 0 0 0 6h5a3 3 0 0 1 0 6H6" {...s} />;
    case 'discounts':
      return (
        <>
          <Path d="M19 5L5 19" {...s} />
          <Circle cx={7} cy={7} r={2.5} {...s} />
          <Circle cx={17} cy={17} r={2.5} {...s} />
        </>
      );
    case 'reports':
      return <Path d="M4 20V10M10 20V4M16 20v-7M22 20H2" {...s} />;
    case 'users':
      return (
        <>
          <Circle cx={12} cy={8} r={4} {...s} />
          <Path d="M4 21a8 8 0 0 1 16 0" {...s} />
        </>
      );
    case 'setup':
      return <Path d="M4 6h10M18 6h2M4 12h4M12 12h8M4 18h12M20 18h0M16 4v4M10 10v4M18 16v4" {...s} />;
    case 'audit':
      return (
        <>
          <Rect x={5} y={3} width={14} height={18} rx={2} {...s} />
          <Path d="M9 8h6M9 12h6M9 16h3" {...s} />
        </>
      );
    case 'more':
      return (
        <>
          <Circle cx={5} cy={12} r={1.3} {...s} />
          <Circle cx={12} cy={12} r={1.3} {...s} />
          <Circle cx={19} cy={12} r={1.3} {...s} />
        </>
      );
    case 'eye':
      return (
        <>
          <Path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12z" {...s} />
          <Circle cx={12} cy={12} r={3} {...s} />
        </>
      );
    case 'eyeOff':
      return (
        <>
          <Path d="M9.9 5.2A10.4 10.4 0 0 1 12 5c6.4 0 10 7 10 7a17 17 0 0 1-2.6 3.5M6.6 6.6A16.5 16.5 0 0 0 2 12s3.6 7 10 7a9.8 9.8 0 0 0 5.4-1.6" {...s} />
          <Path d="M9.9 9.9a3 3 0 0 0 4.2 4.2M3 3l18 18" {...s} />
        </>
      );
    case 'store':
      return <Path d="M3 9l1.5-5h15L21 9M3 9v11h18V9M3 9h18M9 20v-6h6v6" {...s} />;
    case 'bolt':
      return <Path d="M13 2L4 14h7l-1 8 9-12h-7z" {...s} />;
    case 'briefcase':
      return (
        <>
          <Rect x={3} y={7} width={18} height={13} rx={2} {...s} />
          <Path d="M9 7V5a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v2M3 13h18" {...s} />
        </>
      );
    case 'arrowLeft':
      return <Path d="M19 12H5M11 6l-6 6 6 6" {...s} />;
    case 'arrowRight':
      return <Path d="M5 12h14M13 6l6 6-6 6" {...s} />;
    case 'search':
      return (
        <>
          <Circle cx={11} cy={11} r={7} {...s} />
          <Path d="M20 20l-4-4" {...s} />
        </>
      );
    case 'send':
      return <Path d="M22 2L11 13M22 2l-7 20-4-9-9-4z" {...s} />;
    case 'check':
      return <Path d="M4 12l5 5L20 6" {...s} />;
    case 'phone':
      return <Path d="M5 3h4l2 5-2.5 1.5a11 11 0 0 0 6 6L16 13l5 2v4a2 2 0 0 1-2 2A16 16 0 0 1 3 5a2 2 0 0 1 2-2z" {...s} />;
    case 'mail':
      return (
        <>
          <Rect x={3} y={5} width={18} height={14} rx={2} {...s} />
          <Path d="M3 7l9 6 9-6" {...s} />
        </>
      );
    case 'pin':
      return (
        <>
          <Path d="M12 21s-7-6.2-7-12a7 7 0 0 1 14 0c0 5.8-7 12-7 12z" {...s} />
          <Circle cx={12} cy={9} r={2.5} {...s} />
        </>
      );
    case 'chevronDown':
      return <Path d="M6 9l6 6 6-6" {...s} />;
    case 'filter':
      return <Path d="M4 6h16M7 12h10M10 18h4" {...s} />;
    case 'clock':
      return (
        <>
          <Circle cx={12} cy={12} r={9} {...s} />
          <Path d="M12 7v5l3 2" {...s} />
        </>
      );
  }
}
