import { useMutation } from '@tanstack/react-query';
import { useRouter } from 'expo-router';
import { useState } from 'react';
import { Platform, Pressable, Text, View } from 'react-native';

import { api } from '../src/api/client';
import { useI18n } from '../src/i18n';
import { GlowBackdrop, SoftBackdrop } from '../src/public/Backdrop';
import { Reveal } from '../src/public/motion';
import { Band, PublicShell, useSite } from '../src/public/PublicShell';
import { quoteList, useQuoteList } from '../src/public/quoteList';
import { body, ContactRow, contactRows, display, PageHero, Panel, PillButton, TextLink } from '../src/public/ui';
import { color, font, space } from '../src/theme';
import { ActionError } from '../src/ui/data';
import { dec, isDecimal } from '../src/ui/form';
import { Icon } from '../src/ui/icons';
import { Banner, Field } from '../src/ui/kit';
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
      <View style={{ overflow: 'hidden', flex: 1 }}>
        <SoftBackdrop id="quote-sent" />
        <Band style={{ paddingVertical: phone ? 56 : 112, alignItems: 'center' }}>
          <Reveal style={{ width: '100%', maxWidth: 560 }}>
            <Panel style={{ alignItems: 'center', padding: phone ? 28 : 48, gap: 20 }}>
              <View style={{ width: 84, height: 84, borderRadius: 42, backgroundColor: color.brand, alignItems: 'center', justifyContent: 'center', shadowColor: color.brand, shadowOpacity: 0.35, shadowRadius: 24, shadowOffset: { width: 0, height: 10 } }}>
                <Icon name="check" size={40} color="#FFFFFF" />
              </View>
              <Text style={[display(phone ? 28 : 34), { color: color.ink, textAlign: 'center' }]} accessibilityRole="header">
                {s.quoteSentTitle}
              </Text>
              <Text style={[body(16), { color: color.muted, textAlign: 'center' }]}>{s.quoteSentText}</Text>
              <View style={{ flexDirection: 'row', gap: 24, flexWrap: 'wrap', justifyContent: 'center', alignItems: 'center' }}>
                <PillButton tone="brand" label={s.browseProducts} icon="arrowRight" onPress={() => router.push('/catalogue')} />
                <TextLink label={s.home} onPress={() => router.push('/')} />
              </View>
            </Panel>
          </Reveal>
        </Band>
      </View>
    );
  }

  const contacts = site ? contactRows(site) : [];

  return (
    <>
      <PageHero id="quote" title={s.quoteTitle} intro={s.quoteIntro} icons={['send', 'products', 'check']} />
      <Band style={{ paddingVertical: phone ? 28 : 56 }}>
        <View style={{ flexDirection: phone ? 'column' : 'row', gap: 28, alignItems: 'flex-start' }}>
          <View style={{ flex: phone ? undefined : 3, gap: 20, width: phone ? '100%' : undefined }}>
            <Reveal>
              <Panel>
                <StepTitle n={1} title={s.chosenProducts} count={lines.length} />
                {lines.length ? (
                  lines.map((l) => (
                    <View key={l.product.id} style={{ flexDirection: 'row', flexWrap: phone ? 'wrap' : 'nowrap', gap: space.md, alignItems: 'center', padding: 10, borderRadius: 18, backgroundColor: color.canvas }}>
                      <ProductPhoto productId={l.product.id} imageKey={l.product.image_key} label={l.product.name_en} style={{ width: 60, borderRadius: 12 }} />
                      <View style={{ flex: 1, gap: 2 }}>
                        <Text style={[body(15, font.bold), { color: color.ink, lineHeight: 21 }]} numberOfLines={2}>
                          {lang === 'rw' ? l.product.name_rw : l.product.name_en}
                        </Text>
                        <Pressable accessibilityRole="button" onPress={() => quoteList.remove(l.product.id)} style={{ alignSelf: 'flex-start', minHeight: 32, justifyContent: 'center' }}>
                          <Text style={{ fontFamily: font.semibold, fontSize: 13, color: color.danger }}>{s.remove}</Text>
                        </Pressable>
                      </View>
                      {phone ? (
                        <View style={{ width: '100%' }}>
                          <Field
                            label={`${t.common.qty} (${l.product.unit})`}
                            value={l.qty}
                            onChangeText={(v) => quoteList.setQty(l.product.id, v)}
                            keyboardType="decimal-pad"
                            error={qtyError(l.qty)}
                          />
                        </View>
                      ) : (
                        <View style={{ flexDirection: 'row', alignItems: 'center', gap: 10 }}>
                          <Text style={[body(14, font.medium), { color: color.muted }]}>{`${t.common.qty} (${l.product.unit})`}</Text>
                          <View style={{ width: 96 }}>
                            <Field
                              hideLabel
                              label={`${t.common.qty} (${l.product.unit})`}
                              value={l.qty}
                              onChangeText={(v) => quoteList.setQty(l.product.id, v)}
                              keyboardType="decimal-pad"
                              error={qtyError(l.qty)}
                            />
                          </View>
                        </View>
                      )}
                    </View>
                  ))
                ) : (
                  <View style={{ flexDirection: 'row', gap: 14, alignItems: 'center', padding: 16, borderRadius: 18, borderWidth: 1, borderStyle: 'dashed', borderColor: color.border }}>
                    <Icon name="products" size={24} color={color.muted} />
                    <Text style={[body(15), { color: color.muted, flex: 1 }]}>{s.noneChosen}</Text>
                  </View>
                )}
                <View style={{ alignSelf: 'flex-start' }}>
                  <TextLink label={s.addProducts} onPress={() => router.push('/catalogue')} />
                </View>
              </Panel>
            </Reveal>
            <Reveal delay={100}>
              <Panel>
                <StepTitle n={2} title={s.yourDetails} />
                <View style={{ flexDirection: phone ? 'column' : 'row', gap: 16 }}>
                  <View style={{ flex: phone ? undefined : 1 }}>
                    <Field label={s.yourName} value={f.name} onChangeText={set('name')} autoComplete="name" error={nameError} />
                  </View>
                  <View style={{ flex: phone ? undefined : 1 }}>
                    <Field label={s.phone} value={f.phone} onChangeText={set('phone')} keyboardType="phone-pad" autoComplete="tel" error={phoneError} />
                  </View>
                </View>
                <View style={{ flexDirection: phone ? 'column' : 'row', gap: 16 }}>
                  <View style={{ flex: phone ? undefined : 1 }}>
                    <Field label={`${s.email} (${t.site.optional})`} value={f.email} onChangeText={set('email')} keyboardType="email-address" autoCapitalize="none" autoComplete="email" />
                  </View>
                  <View style={{ flex: phone ? undefined : 1 }}>
                    <Field label={`${s.company} (${t.site.optional})`} value={f.company} onChangeText={set('company')} />
                  </View>
                </View>
                <Field label={s.message} hint={s.messageHint} value={f.message} onChangeText={set('message')} multiline numberOfLines={4} />
                {needsSomething ? <Banner tone="danger">{s.needSomething}</Banner> : null}
                <ActionError error={send.error} />
                <View style={{ alignSelf: phone ? 'stretch' : 'flex-start' }}>
                  <PillButton tone="brand" icon="send" label={s.sendRequest} busy={send.isPending} onPress={submit} />
                </View>
              </Panel>
            </Reveal>
          </View>
          <Reveal delay={160} style={[{ flex: phone ? undefined : 2, width: phone ? '100%' : undefined }, !phone && Platform.OS === 'web' ? ({ position: 'sticky', top: 96 } as object) : null]}>
            <View style={{ borderRadius: 28, overflow: 'hidden' }}>
              <GlowBackdrop id="quote-contact" />
              <View style={{ padding: 28, gap: 16 }}>
                <Text style={[display(26), { color: '#FFFFFF' }]}>{s.contactTitle}</Text>
                <Text style={[body(15), { color: color.onDarkMuted }]}>{s.contactIntro}</Text>
                {contacts.map((c) => (
                  <ContactRow key={c.icon} {...c} />
                ))}
              </View>
            </View>
          </Reveal>
        </View>
      </Band>
    </>
  );
}

function StepTitle({ n, title, count }: { n: number; title: string; count?: number }) {
  return (
    <View style={{ flexDirection: 'row', alignItems: 'center', gap: 12 }}>
      <View style={{ width: 34, height: 34, borderRadius: 11, backgroundColor: color.accent, alignItems: 'center', justifyContent: 'center' }}>
        <Text style={{ fontFamily: font.displayHeavy, fontSize: 16, color: color.ink }}>{n}</Text>
      </View>
      <Text style={[display(22), { color: color.ink, lineHeight: 28, flex: 1 }]} accessibilityRole="header">
        {title}
      </Text>
      {count ? (
        <View style={{ minWidth: 30, paddingHorizontal: 10, height: 30, borderRadius: 15, backgroundColor: color.brandTint, alignItems: 'center', justifyContent: 'center' }}>
          <Text style={{ fontFamily: font.bold, fontSize: 13, color: color.brand }}>{count}</Text>
        </View>
      ) : null}
    </View>
  );
}
