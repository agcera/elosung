import { useState } from 'react';
import { Pressable, Text, View } from 'react-native';

import { qs } from '../../src/api/client';
import { useApi, useList, useSearchTerm } from '../../src/api/hooks';
import type { ActivityEntry, ActivityNow, OnlineVisit, UsageBucket } from '../../src/api/types';
import { clock, date, dateTime } from '../../src/format';
import { fill, useI18n } from '../../src/i18n';
import type { Dictionary } from '../../src/i18n/en';
import { NAV } from '../../src/nav';
import { color, space, type } from '../../src/theme';
import { Badge, ErrorRetry, FilterBar, KV, Pager, Row, Section, Segmented, Sheet, Skeleton, TableList } from '../../src/ui/data';
import { dateRange, rangeOk, SelectField, today } from '../../src/ui/form';
import { GroupTabs } from '../../src/ui/GroupTabs';
import { Screen, Stat } from '../../src/ui/kit';
import { RoleGate } from '../../src/ui/SectionStack';

type Kind = ActivityEntry['kind'];
type Period = keyof Dictionary['activity']['periods'];

const CHART_HEIGHT = 140;

/** The menu name of the section a path belongs to. */
const sectionName = (t: Dictionary, path: string) =>
  path === '/' ? t.site.home : (NAV.find((n) => path === n.href || path.startsWith(`${n.href}/`))?.label(t) ?? path);

const whenText = (iso: string) => `${date(iso)} ${clock(iso)}`;

export default function ActivityScreen() {
  const { t } = useI18n();
  return (
    <RoleGate route="activity">
      <Screen title={t.activity.title}>
        <GroupTabs route="activity" />
        <OnlineNow />
        <UsersOverTime />
        <ActivityLog />
      </Screen>
    </RoleGate>
  );
}

function OnlineNow() {
  const { t } = useI18n();
  const A = t.activity;
  const now = useApi<ActivityNow>('/activity/now', { refetchInterval: 10_000 });
  const [open, setOpen] = useState<OnlineVisit | null>(null);
  return (
    <>
      {now.data ? (
        <View style={{ flexDirection: 'row', flexWrap: 'wrap', gap: space.md }}>
          <Stat label={A.onlineNow} value={String(new Set(now.data.online.map((v) => v.user_id)).size)} />
          <Stat label={A.usersToday} value={String(now.data.users_today)} />
          <Stat label={A.users7} value={String(now.data.users_7_days)} />
          <Stat label={A.users30} value={String(now.data.users_30_days)} />
        </View>
      ) : null}
      <Section title={A.onlineNow}>
        <TableList
          query={now}
          items={now.data?.online}
          keyOf={(v) => v.id}
          onPress={setOpen}
          empty={{ icon: 'users', title: A.nobody }}
          columns={[
            { key: 'user', label: A.user, flex: 1.6, cell: (v) => v.full_name },
            { key: 'role', label: t.users.role, cell: (v) => t.roles[v.role] },
            { key: 'screen', label: A.screen, flex: 1.2, cell: (v) => sectionName(t, v.screen) },
            { key: 'device', label: A.device, cell: (v) => A.platforms[v.platform] },
            { key: 'since', label: A.since, flex: 1.2, cell: (v) => dateTime(v.started_at) },
          ]}
          row={(v) => (
            <Row
              key={v.id}
              title={v.full_name}
              subtitle={`${sectionName(t, v.screen)} · ${A.platforms[v.platform]} · ${A.since} ${dateTime(v.started_at)}`}
              onPress={() => setOpen(v)}
            />
          )}
        />
      </Section>
      <Sheet visible={!!open} title={open?.full_name ?? ''} onClose={() => setOpen(null)}>
        {open ? (
          <View style={{ gap: space.sm }}>
            <KV label={t.users.role} value={t.roles[open.role]} />
            <KV label={A.screen} value={open.screen} />
            <KV label={A.since} value={whenText(open.started_at)} />
            <KV label={A.lastSeen} value={whenText(open.last_seen_at)} />
            <KV label={A.device} value={A.platforms[open.platform]} />
            <KV label={A.browser} value={open.user_agent ?? '—'} />
            <KV label={A.ip} value={open.ip_address ?? '—'} />
          </View>
        ) : null}
      </Sheet>
    </>
  );
}

const bucketLabel = (by: Period, iso: string) => {
  if (by === 'seconds') return clock(iso);
  if (by === 'minutes' || by === 'hours') return clock(iso).slice(0, 5);
  return by === 'months' ? date(iso).slice(3) : date(iso).slice(0, 5);
};

/** Different users per period, as columns; the line above names the column pointed at, else the latest. */
function UsersOverTime() {
  const { t } = useI18n();
  const A = t.activity;
  const [by, setBy] = useState<Period>('hours');
  const [picked, setPicked] = useState<number | null>(null);
  const usage = useApi<UsageBucket[]>(`/activity/usage${qs({ by })}`, { refetchInterval: 30_000 });
  const buckets = usage.data;
  const most = Math.max(1, ...(buckets ?? []).map((b) => b.users));
  const text = (b: UsageBucket) => `${bucketLabel(by, b.starts_at)} · ${fill(A.users, { count: b.users })}`;
  const shown = buckets?.[picked ?? buckets.length - 1];
  return (
    <Section title={A.overTime}>
      <Segmented<Period>
        label={A.period}
        value={by}
        options={(Object.keys(A.periods) as Period[]).map((p) => ({ value: p, label: A.periods[p] }))}
        onChange={(p) => {
          setBy(p);
          setPicked(null);
        }}
      />
      {buckets && shown ? (
        <View style={{ gap: space.sm }}>
          <Text style={[type.label, { color: color.ink }]}>{text(shown)}</Text>
          <View style={{ flexDirection: 'row', gap: space.sm }}>
            <View style={{ height: CHART_HEIGHT, justifyContent: 'space-between', alignItems: 'flex-end' }}>
              <Text style={[type.small, { color: color.muted, marginTop: -8 }]}>{most}</Text>
              <Text style={[type.small, { color: color.muted, marginBottom: -8 }]}>0</Text>
            </View>
            <View style={{ flex: 1, height: CHART_HEIGHT, flexDirection: 'row', borderTopWidth: 1, borderBottomWidth: 1, borderColor: color.border }}>
              {buckets.map((b, i) => (
                <Pressable
                  key={b.starts_at}
                  accessibilityRole="button"
                  accessibilityLabel={text(b)}
                  onPress={() => setPicked(i)}
                  onHoverIn={() => setPicked(i)}
                  onHoverOut={() => setPicked(null)}
                  onFocus={() => setPicked(i)}
                  onBlur={() => setPicked(null)}
                  style={{ flex: 1, justifyContent: 'flex-end', alignItems: 'center', paddingHorizontal: 1, backgroundColor: picked === i ? color.canvas : 'transparent' }}
                >
                  <View
                    style={{
                      width: '100%',
                      maxWidth: 24,
                      height: `${(b.users / most) * 100}%`,
                      borderTopLeftRadius: 4,
                      borderTopRightRadius: 4,
                      backgroundColor: picked === i ? color.brandDark : color.brand,
                    }}
                  />
                </Pressable>
              ))}
            </View>
          </View>
          <View style={{ flexDirection: 'row', justifyContent: 'space-between', paddingLeft: space.lg }}>
            <Text style={[type.small, { color: color.muted }]}>{bucketLabel(by, buckets[0].starts_at)}</Text>
            <Text style={[type.small, { color: color.muted }]}>{bucketLabel(by, buckets[buckets.length - 1].starts_at)}</Text>
          </View>
        </View>
      ) : usage.isError ? (
        <ErrorRetry error={usage.error} onRetry={() => usage.refetch()} />
      ) : (
        <Skeleton height={CHART_HEIGHT + 60} />
      )}
    </Section>
  );
}

function ActivityLog() {
  const { t } = useI18n();
  const A = t.activity;
  const [q, setQ] = useState('');
  const search = useSearchTerm(q);
  const [kind, setKind] = useState<Kind | ''>('');
  const [from, setFrom] = useState(today(-7));
  const [to, setTo] = useState(today());
  const [page, setPage] = useState(1);
  const [open, setOpen] = useState<ActivityEntry | null>(null);
  const list = useList<ActivityEntry>(rangeOk(from, to) ? `/activity/log${qs({ q: search, kind, from, to, page, per_page: 25 })}` : null);
  const change = <T,>(fn: (v: T) => void) => (v: T) => {
    fn(v);
    setPage(1);
  };
  const what = (e: ActivityEntry) => {
    if (e.kind === 'SCREEN') return sectionName(t, e.screen ?? '');
    const detail = e.detail ?? '';
    if (e.kind === 'APP_ERROR') return detail;
    const section = sectionName(t, detail);
    return section === detail ? `${e.method} ${detail}` : `${section} · ${e.method} ${detail}`;
  };
  const badge = (e: ActivityEntry) => {
    if (e.kind === 'APP_ERROR') return <Badge label={A.kinds.APP_ERROR} tone="danger" />;
    if (e.kind === 'SCREEN') return <Badge label={A.kinds.SCREEN} />;
    if ((e.status ?? 0) >= 500) return <Badge label={A.failed} tone="danger" />;
    return (e.status ?? 0) >= 400 ? <Badge label={A.refused} tone="warning" /> : <Badge label={A.kinds.REQUEST} tone="success" />;
  };
  return (
    <>
      <Text style={[type.heading, { color: color.ink }]} accessibilityRole="header">
        {A.log}
      </Text>
      <FilterBar search={q} onSearch={change(setQ)} hint={A.searchHint} active={Number(!!kind)}>
        {dateRange(t, { from, to, onFrom: change(setFrom), onTo: change(setTo) })}
        <SelectField<Kind | ''>
          label={A.kind}
          value={kind}
          options={[{ value: '', label: t.common.all }, ...(Object.keys(A.kinds) as Kind[]).map((k) => ({ value: k, label: A.kinds[k] }))]}
          onChange={change(setKind)}
        />
      </FilterBar>
      <TableList
        query={list}
        items={list.data?.items}
        keyOf={(e) => e.id}
        onPress={setOpen}
        empty={{ icon: 'clock', ...t.empty.activity }}
        filtered={!!(q || kind)}
        columns={[
          { key: 'when', label: A.when, flex: 1.2, cell: (e) => whenText(e.occurred_at) },
          { key: 'user', label: A.user, flex: 1.4, cell: (e) => e.full_name },
          { key: 'kind', label: A.kind, flex: 1, cell: badge },
          { key: 'what', label: A.what, flex: 2, cell: what },
        ]}
        row={(e) => (
          <Row
            key={e.id}
            title={e.full_name}
            subtitle={whenText(e.occurred_at)}
            note={what(e)}
            badge={badge(e)}
            onPress={() => setOpen(e)}
          />
        )}
      />
      {list.data ? <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} /> : null}
      <Sheet visible={!!open} title={open ? A.kinds[open.kind] : ''} onClose={() => setOpen(null)}>
        {open ? (
          <View style={{ gap: space.sm }}>
            <KV label={A.when} value={whenText(open.occurred_at)} />
            <KV label={A.user} value={open.full_name} />
            {open.screen ? <KV label={A.screen} value={open.screen} /> : null}
            {open.kind !== 'SCREEN' ? <KV label={A.what} value={what(open)} /> : null}
            {open.status !== null ? <KV label={A.result} value={String(open.status)} /> : null}
            {open.duration_ms !== null ? <KV label={A.duration} value={`${open.duration_ms} ms`} /> : null}
            <KV label={A.ip} value={open.ip_address ?? '—'} />
          </View>
        ) : null}
      </Sheet>
    </>
  );
}
