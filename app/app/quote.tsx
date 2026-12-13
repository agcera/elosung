import { useMutation } from '@tanstack/react-query';
import { useRouter } from 'expo-router';
import { useState } from 'react';
import { Pressable, Text, View } from 'react-native';

import { api } from '../src/api/client';
import { useI18n } from '../src/i18n';
import { Band, ContactLines, PublicShell, useSite } from '../src/public/PublicShell';
import { quoteList, useQuoteList } from '../src/public/quoteList';
import { color, radius, space, type } from '../src/theme';
import { ActionError } from '../src/ui/data';
import { dec, isDecimal } from '../src/ui/form';
import { Banner, Button, Card, Field } from '../src/ui/kit';
import { useLayoutKind } from '../src/ui/layout';
import { ProductPhoto } from '../src/ui/ProductImage';

type Body = {
  name: string;
  phone: string;
  email: string | null;
  company: string | null;
  message: string | null;
  items: { product_id: string; qty: string }[];
};

export default function QuotePage() {
  return (
    <PublicShell>
      <QuoteBody />
    </PublicShell>
  );
}

function QuoteBody() {
  const { t, lang } = useI18n();
  const router = useRouter();
  const phone = useLayoutKind() === 'phone';
  const site = useSite().data;
  const lines = useQuoteList();
  const [f, setF] = useState({ name: '', phone: '', email: '', company: '', message: '' });
  const [tried, setTried] = useState(false);
  const [sent, setSent] = useState(false);
  const send = useMutation({
    mutationFn: (body: Body) => api('/public/quote-requests', { method: 'POST', json: body }),
  });
  const set = (k: keyof typeof f) => (v: string) => setF((x) => ({ ...x, [k]: v }));
  const s = t.site;

  const nameError = tried && !f.name.trim() ? t.common.required : null;
  const phoneError = tried && f.phone.replace(/\D/g, '').length < 5 ? s.phoneInvalid : null;
  const qtyError = (q: string) => (tried && !(isDecimal(q) && Number(dec(q)) > 0) ? s.qtyInvalid : null);
  const needsSomething = tried && !lines.length && !f.message.trim();

  const submit = () => {
    setTried(true);
    const badQty = lines.some((l) => !(isDecimal(l.qty) && Number(dec(l.qty)) > 0));
    if (!f.name.trim() || f.phone.replace(/\D/g, '').length < 5 || badQty || (!lines.length && !f.message.trim())) return;
    const opt = (v: string) => v.trim() || null;
    send.mutate(
      {
        name: f.name.trim(),
        phone: f.phone.trim(),
        email: opt(f.email),
        company: opt(f.company),
        message: opt(f.message),
        items: lines.map((l) => ({ product_id: l.product.id, qty: dec(l.qty) })),
      },
      {
        onSuccess: () => {
          quoteList.clear();
          setSent(true);
        },
      },
    );
  };

  if (sent) {
    return (
      <Band>
        <Card style={{ gap: space.md, maxWidth: 640 }}>
          <Text style={[type.title, { color: color.ink }]} accessibilityRole="header">
            {s.quoteSentTitle}
          </Text>
          <Text style={[type.body, { color: color.text }]}>{s.quoteSentText}</Text>
          <View style={{ flexDirection: 'row', gap: space.sm, flexWrap: 'wrap' }}>
            <Button label={s.browseProducts} onPress={() => router.push('/catalogue')} />
            <Button variant="secondary" label={s.home} onPress={() => router.push('/')} />
          </View>
        </Card>
      </Band>
    );
  }

  return (
    <Band>
      <Text style={[type.title, { color: color.ink }]} accessibilityRole="header">
        {s.quoteTitle}
      </Text>
      <Text style={[type.body, { color: color.muted, maxWidth: 720 }]}>{s.quoteIntro}</Text>
      <View style={{ flexDirection: phone ? 'column' : 'row', gap: space.xl, alignItems: 'flex-start' }}>
        <Card style={{ flex: phone ? undefined : 3, gap: space.md, width: phone ? '100%' : undefined }}>
          <Text style={[type.heading, { color: color.ink }]}>{s.chosenProducts}</Text>
          {lines.length ? (
            lines.map((l) => (
              <View key={l.product.id} style={{ flexDirection: 'row', gap: space.md, alignItems: 'center' }}>
                <ProductPhoto productId={l.product.id} imageKey={l.product.image_key} label={l.product.name_en} style={{ width: 56 }} />
                <View style={{ flex: 1, gap: 2 }}>
                  <Text style={[type.body, { color: color.ink, fontWeight: '600' }]} numberOfLines={2}>
                    {lang === 'rw' ? l.product.name_rw : l.product.name_en}
                  </Text>
                  <Pressable accessibilityRole="button" onPress={() => quoteList.remove(l.product.id)} style={{ alignSelf: 'flex-start', minHeight: 32, justifyContent: 'center' }}>
                    <Text style={[type.small, { color: color.danger }]}>{s.remove}</Text>
                  </Pressable>
                </View>
                <View style={{ width: 110 }}>
                  <Field
                    label={`${t.common.qty} (${l.product.unit})`}
                    value={l.qty}
                    onChangeText={(v) => quoteList.setQty(l.product.id, v)}
                    keyboardType="decimal-pad"
                    error={qtyError(l.qty)}
                  />
                </View>
              </View>
            ))
          ) : (
            <Text style={[type.body, { color: color.muted }]}>{s.noneChosen}</Text>
          )}
          <View style={{ alignSelf: 'flex-start' }}>
            <Button variant="secondary" label={s.addProducts} onPress={() => router.push('/catalogue')} />
          </View>
          <View style={{ height: 1, backgroundColor: color.border, marginVertical: space.sm }} />
          <Field label={s.yourName} value={f.name} onChangeText={set('name')} autoComplete="name" error={nameError} />
          <Field label={s.phone} value={f.phone} onChangeText={set('phone')} keyboardType="phone-pad" autoComplete="tel" error={phoneError} />
          <Field label={`${s.email} (${t.site.optional})`} value={f.email} onChangeText={set('email')} keyboardType="email-address" autoCapitalize="none" autoComplete="email" />
          <Field label={`${s.company} (${t.site.optional})`} value={f.company} onChangeText={set('company')} />
          <Field label={s.message} hint={s.messageHint} value={f.message} onChangeText={set('message')} multiline numberOfLines={4} />
          {needsSomething ? <Banner tone="danger">{s.needSomething}</Banner> : null}
          <ActionError error={send.error} />
          <View style={{ alignSelf: 'flex-start' }}>
            <Button label={s.sendRequest} busy={send.isPending} onPress={submit} />
          </View>
        </Card>
        <View style={{ flex: phone ? undefined : 2, gap: space.md, padding: space.lg, borderRadius: radius.lg, borderWidth: 1, borderColor: color.border, backgroundColor: color.surface, width: phone ? '100%' : undefined }}>
          <Text style={[type.heading, { color: color.ink }]}>{s.contactTitle}</Text>
          <Text style={[type.small, { color: color.muted }]}>{s.contactIntro}</Text>
          {site ? <ContactLines site={site} /> : null}
        </View>
      </View>
    </Band>
  );
}
