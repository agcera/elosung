import { Text } from 'react-native';

import { color, font, type } from '../theme';
import { useStores } from './form';

type Props = { id?: string; name: string; main?: boolean };

/**
 * A store's name for use inside text, with the main store in its own colour. Pass `main` when the
 * API says so; otherwise it is looked up among the stores the user can see.
 */
export function StoreName({ id, name, main }: Props) {
  const stores = useStores();
  const isMain = main ?? stores.data?.some((s) => s.id === id && s.store_type === 'MAIN');
  return isMain ? <Text style={{ color: color.mainStore, fontFamily: font.semibold }}>{name}</Text> : <>{name}</>;
}

/** `StoreName` as text of its own, for a `KV` value. */
export function StoreValue(props: Props) {
  return (
    <Text style={[type.body, { color: color.ink, textAlign: 'right', flexShrink: 1 }]}>
      <StoreName {...props} />
    </Text>
  );
}
