import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from 'react';

import * as client from '../api/client';
import type { Me } from '../api/client';
import { useI18n } from '../i18n';
import { clearCache } from '../query';

type AuthState =
  | { status: 'loading' }
  | { status: 'signedOut' }
  | { status: 'signedIn'; user: Me };

type Auth = AuthState & {
  signIn: (identifier: string, password: string) => Promise<void>;
  signOut: () => Promise<void>;
};

const AuthContext = createContext<Auth | null>(null);

export function AuthProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<AuthState>({ status: 'loading' });
  const { setLang } = useI18n();

  const enter = useCallback(
    (user: Me) => {
      setLang(user.preferred_language);
      setState({ status: 'signedIn', user });
    },
    [setLang],
  );

  useEffect(() => {
    client.setSessionLostHandler(() => setState({ status: 'signedOut' }));
    client.refreshSession().then((user) => (user ? enter(user) : setState({ status: 'signedOut' })));
    return () => client.setSessionLostHandler(null);
  }, [enter]);

  const signIn = useCallback(
    async (identifier: string, password: string) => enter(await client.login(identifier, password)),
    [enter],
  );

  const signOut = useCallback(async () => {
    try {
      await client.logout();
    } finally {
      await clearCache();
      setState({ status: 'signedOut' });
    }
  }, []);

  const value = useMemo(() => ({ ...state, signIn, signOut }), [state, signIn, signOut]);
  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}

export function useAuth(): Auth {
  const ctx = useContext(AuthContext);
  if (!ctx) throw new Error('useAuth outside AuthProvider');
  return ctx;
}

/** The signed-in user; only for screens behind the signed-in guard. */
export function useUser(): Me {
  const auth = useAuth();
  if (auth.status !== 'signedIn') throw new Error('useUser while signed out');
  return auth.user;
}
