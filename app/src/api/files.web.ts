import { apiBytes } from './client';

const MIME: Record<string, string> = {
  pdf: 'application/pdf',
  xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  png: 'image/png',
  webp: 'image/webp',
};

/** Downloads an authenticated file through the browser. */
export async function saveFile(path: string, filename: string, mimeType?: string): Promise<void> {
  const bytes = await apiBytes(path);
  const ext = (filename.split('.').pop() ?? '').toLowerCase();
  const type = mimeType ?? MIME[ext];
  const url = URL.createObjectURL(new Blob([bytes], { type }));
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}
