/// <reference types="jest" />
import { screen, waitFor } from '@testing-library/react-native';
import { Linking } from 'react-native';

import type { Me } from '../api/client';
import type { AppBuild } from '../api/types';
import DashboardScreen from '../../app/(app)/dashboard';
import { en, fakeApi, press, renderScreen, users } from '../testing/harness';

let mockUser: Me = users.marketer;
jest.mock('expo-router', () => ({ useRouter: () => ({ push: jest.fn() }) }));
jest.mock('../auth/AuthProvider', () => ({ useUser: () => mockUser }));
jest.mock('../ui/CodeSearch', () => ({ CodeSearch: () => null }));

const url = 'https://expo.dev/artifacts/eas/7.apk';
const build: AppBuild = { version: '0.1.0', build_number: '7', download_url: url, finished_at: '2027-01-01T10:00:00Z' };

const api = (latest: AppBuild | null) =>
  fakeApi([
    ['GET', '/dashboard', { json: { role: 'MARKETER', proformas_open: 3 } }],
    ['GET', '/app-builds/latest', { json: latest }],
  ]);

beforeEach(() => {
  mockUser = users.marketer;
});

it('offers the newest Android build to staff', async () => {
  const open = jest.spyOn(Linking, 'openURL').mockResolvedValue(undefined);
  api(build);
  await renderScreen(<DashboardScreen />);
  await screen.findByText('Version 0.1.0 (7), 01/01/2027');
  await press(en.dashboard.androidDownload);
  expect(open).toHaveBeenCalledWith(url);
});

it('says when the download has expired instead of offering a dead link', async () => {
  api({ ...build, download_url: null });
  await renderScreen(<DashboardScreen />);
  await screen.findByText(en.dashboard.androidExpired);
  expect(screen.queryByRole('button', { name: en.dashboard.androidDownload })).toBeNull();
});

it('shows nothing before the first build', async () => {
  const calls = api(null);
  await renderScreen(<DashboardScreen />);
  await screen.findByText(en.dashboard.proformasOpen);
  await waitFor(() => expect(calls.some((c) => c.path === '/app-builds/latest')).toBe(true));
  expect(screen.queryByText(en.dashboard.androidApp)).toBeNull();
});

it('does not ask for builds for customers', async () => {
  mockUser = { ...users.marketer, role: 'CUSTOMER' };
  const calls = api(build);
  await renderScreen(<DashboardScreen />);
  await screen.findByText(en.dashboard.proformasOpen);
  expect(calls.map((c) => c.path)).toEqual(['/dashboard']);
});
