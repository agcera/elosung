import * as SecureStore from 'expo-secure-store';

// Mobile only: the refresh token lives in the platform keychain/keystore.
// Web never stores it; the API keeps it in an HttpOnly cookie.
const KEY = 'elosung.refresh';

export const tokenStore = {
  get: () => SecureStore.getItemAsync(KEY),
  set: (value: string) => SecureStore.setItemAsync(KEY, value),
  clear: () => SecureStore.deleteItemAsync(KEY),
};
