import { File, Paths } from 'expo-file-system';
import * as Sharing from 'expo-sharing';

import { apiBytes } from './client';

const MIME: Record<string, string> = {
  pdf: 'application/pdf',
  xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  png: 'image/png',
  webp: 'image/webp',
};

/** Downloads an authenticated file into the cache and opens the share sheet. */
export async function saveFile(path: string, filename: string, mimeType?: string): Promise<void> {
  const bytes = await apiBytes(path);
  const file = new File(Paths.cache, filename);
  if (file.exists) file.delete();
  file.create();
  await file.write(new Uint8Array(bytes));
  const ext = (filename.split('.').pop() ?? '').toLowerCase();
  const type = mimeType ?? MIME[ext];
  await Sharing.shareAsync(file.uri, { mimeType: type, dialogTitle: filename });
}
