import { randomUUID } from 'expo-crypto';
import { usePathname } from 'expo-router';
import { useEffect } from 'react';
import { AppState, Platform } from 'react-native';

import { api } from './api/client';

/** The API counts a user as online while these keep coming (ONLINE_SECS in backend/api/src/activity.rs). */
const PING_MS = 30_000;

const TAB_KEY = 'elosung.app_id';

/** This running copy of the app; another tab or phone has its own. A browser tab keeps it when the page reloads. */
const appId = (Platform.OS === 'web' && typeof window !== 'undefined' && window.sessionStorage.getItem(TAB_KEY)) || randomUUID();
if (Platform.OS === 'web' && typeof window !== 'undefined') window.sessionStorage.setItem(TAB_KEY, appId);

/** Tells the API which screen the signed-in user has open, and about errors the app did not handle. */
export function useActivityReports() {
  const screen = usePathname();
  useEffect(() => {
    // A lost report must not disturb the user; the next one follows within seconds.
    const send = (path: string, json: object) => void api(path, { method: 'POST', json: { platform: Platform.OS, screen, ...json } }).catch(() => {});
    const ping = () => {
      if (AppState.currentState !== 'background') send('/activity/ping', { app_id: appId });
    };
    ping();
    const timer = setInterval(ping, PING_MS);
    const appState = AppState.addEventListener('change', ping);
    const stopErrors = onUnhandledError((message) => send('/activity/errors', { message: message.slice(0, 500) }));
    return () => {
      clearInterval(timer);
      appState.remove();
      stopErrors();
    };
  }, [screen]);
}

type ErrorHandler = (error: unknown, isFatal?: boolean) => void;
type ErrorUtils = { getGlobalHandler: () => ErrorHandler; setGlobalHandler: (h: ErrorHandler) => void };

function onUnhandledError(report: (message: string) => void): () => void {
  if (Platform.OS === 'web') {
    const onError = (e: ErrorEvent) => report(e.message || String(e.error));
    const onRejection = (e: PromiseRejectionEvent) => report(String(e.reason));
    window.addEventListener('error', onError);
    window.addEventListener('unhandledrejection', onRejection);
    return () => {
      window.removeEventListener('error', onError);
      window.removeEventListener('unhandledrejection', onRejection);
    };
  }
  const { ErrorUtils } = globalThis as unknown as { ErrorUtils: ErrorUtils };
  const previous = ErrorUtils.getGlobalHandler();
  ErrorUtils.setGlobalHandler((error, isFatal) => {
    report(String(error));
    previous(error, isFatal);
  });
  return () => ErrorUtils.setGlobalHandler(previous);
}
