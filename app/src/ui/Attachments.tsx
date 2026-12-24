import * as DocumentPicker from 'expo-document-picker';
import { useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { ActivityIndicator, Text, View } from 'react-native';

import { useUser } from '../auth/AuthProvider';
import { api, qs } from '../api/client';
import { saveFile } from '../api/files';
import { useApi } from '../api/hooks';
import { readPicked } from '../api/pickedFile';
import { dateTime } from '../format';
import { fill, useI18n } from '../i18n';
import { color, space, type } from '../theme';
import { ActionError, ErrorRetry, Row, Section, Sheet, Toolbar } from './data';
import { Banner, Button } from './kit';

export const MAX_ATTACHMENT_BYTES = 10 * 1024 * 1024;
const TYPES = ['application/pdf', 'image/jpeg', 'image/png', 'image/webp'];

export type AttachmentOwner = 'purchases' | 'transfers' | 'sales' | 'payments' | 'expenses';

export type Attachment = {
  id: string;
  file_name: string;
  content_type: string;
  size_bytes: number;
  uploaded_by_name: string;
  uploaded_at: string;
};

class FileTooLarge extends Error {}

/** Admins everywhere; store managers on documents of one of their stores. */
export function canSeeAttachments(me: { role: string; store_id: string | null }, stores: string[]): boolean {
  return me.role === 'ADMIN' || (me.role === 'STORE_MANAGER' && !!me.store_id && stores.includes(me.store_id));
}

function size(bytes: number): string {
  return bytes >= 1024 * 1024 ? `${(bytes / 1024 / 1024).toFixed(1)} MB` : `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

/** Files attached to a document: list, download, upload; admins can remove one from the list. */
/** A file chosen on the device, not yet uploaded. */
export type PickedFile = { name: string; blob: Blob; type: string };

/** Opens the file picker; null when cancelled. Throws FileTooLarge over the limit. */
export async function pickAttachment(): Promise<PickedFile | null> {
  const picked = await DocumentPicker.getDocumentAsync({ type: TYPES, copyToCacheDirectory: true });
  const asset = picked.canceled ? null : picked.assets[0];
  if (!asset) return null;
  const blob = await readPicked(asset);
  if (blob.size > MAX_ATTACHMENT_BYTES) throw new FileTooLarge();
  return { name: asset.name, blob, type: asset.mimeType || blob.type || 'application/octet-stream' };
}

export function uploadAttachment(owner: AttachmentOwner, id: string, f: PickedFile) {
  return api(`/${owner}/${id}/attachments${qs({ file_name: f.name })}`, { method: 'POST', body: f.blob, headers: { 'Content-Type': f.type } });
}

/** Files to attach once the document is saved (used on "new" forms). */
export function PendingFiles({ label, files, onChange }: { label: string; files: PickedFile[]; onChange: (f: PickedFile[]) => void }) {
  const { t } = useI18n();
  const [tooLarge, setTooLarge] = useState(false);
  const add = async () => {
    setTooLarge(false);
    try {
      const f = await pickAttachment();
      if (f) onChange([...files, f]);
    } catch (e) {
      if (e instanceof FileTooLarge) setTooLarge(true);
      else throw e;
    }
  };
  return (
    <View style={{ gap: space.sm }}>
      <Text style={[type.label, { color: color.text }]}>{label}</Text>
      <View style={{ flexDirection: 'row', alignItems: 'center', gap: space.md }}>
        <Button small variant="secondary" label={t.attachments.add} onPress={add} />
        <Text style={[type.small, { color: color.muted, flexShrink: 1 }]}>{t.attachments.hint}</Text>
      </View>
      {tooLarge ? <Banner tone="danger">{t.attachments.tooLarge}</Banner> : null}
      {files.map((f, i) => (
        <Row
          key={`${f.name}-${i}`}
          title={f.name}
          subtitle={size(f.blob.size)}
          badge={<Button variant="ghost" label={t.attachments.remove} onPress={() => onChange(files.filter((_, j) => j !== i))} />}
        />
      ))}
    </View>
  );
}

export function Attachments({ owner, id }: { owner: AttachmentOwner; id: string }) {
  const { t } = useI18n();
  const me = useUser();
  const qc = useQueryClient();
  const path = `/${owner}/${id}/attachments`;
  const files = useApi<Attachment[]>(path);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const [tooLarge, setTooLarge] = useState(false);
  const [removing, setRemoving] = useState<Attachment | null>(null);

  async function run(work: () => Promise<unknown>) {
    setBusy(true);
    setError(null);
    setTooLarge(false);
    try {
      await work();
      await qc.invalidateQueries({ queryKey: [path] });
    } catch (e) {
      if (e instanceof FileTooLarge) setTooLarge(true);
      else setError(e);
    } finally {
      setBusy(false);
    }
  }

  const add = () =>
    run(async () => {
      const f = await pickAttachment();
      if (f) await uploadAttachment(owner, id, f);
    });

  const download = (a: Attachment) => run(() => saveFile(`/attachments/${a.id}`, a.file_name, a.content_type));

  const remove = (a: Attachment) =>
    run(async () => {
      await api(`/attachments/${a.id}`, { method: 'DELETE' });
      setRemoving(null);
    });

  return (
    <Section title={t.attachments.title} action={<Button variant="secondary" label={t.attachments.add} busy={busy} onPress={add} />}>
      <Text style={[type.small, { color: color.muted }]}>{t.attachments.hint}</Text>
      {files.isError ? (
        <ErrorRetry error={files.error} onRetry={() => files.refetch()} />
      ) : !files.data ? (
        <ActivityIndicator color={color.brand} />
      ) : files.data.length === 0 ? (
        <Text style={[type.body, { color: color.muted }]}>{t.attachments.empty}</Text>
      ) : (
        files.data.map((a) => (
          <Row
            key={a.id}
            title={a.file_name}
            subtitle={[fill(t.attachments.uploadedBy, { name: a.uploaded_by_name }), dateTime(a.uploaded_at), size(a.size_bytes)].join(' · ')}
            badge={
              <Toolbar>
                <Button variant="ghost" label={t.attachments.open} disabled={busy} onPress={() => download(a)} />
                {me.role === 'ADMIN' ? (
                  <Button variant="ghost" label={t.attachments.remove} disabled={busy} onPress={() => setRemoving(a)} />
                ) : null}
              </Toolbar>
            }
          />
        ))
      )}
      {tooLarge ? <Banner tone="danger">{t.attachments.tooLarge}</Banner> : null}
      <ActionError error={error} />
      <Sheet visible={!!removing} title={`${t.attachments.remove} · ${removing?.file_name ?? ''}`} onClose={() => setRemoving(null)}>
        <Text style={[type.body, { color: color.ink }]}>{t.attachments.removeConfirm}</Text>
        <ActionError error={error} />
        <Button variant="danger" label={t.attachments.remove} busy={busy} onPress={() => removing && remove(removing)} />
      </Sheet>
    </Section>
  );
}
