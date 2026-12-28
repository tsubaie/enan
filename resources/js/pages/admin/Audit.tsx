import { Head, router } from '@inertiajs/react';
import {
    Activity,
    Archive,
    ArrowUpDown,
    CircleCheck,
    Download,
    LogIn,
    Pencil,
    Plus,
    RotateCcw,
    ShieldX,
    Trash2,
    type LucideIcon,
} from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useMessages, useTranslations } from 'use-intl';

import { AuditDiff, changesOf } from '@/components/AuditDiff';
import { ChoiceSelect } from '@/components/ChoiceSelect';
import { DatePicker } from '@/components/DatePicker';
import { ShowMore } from '@/components/ShowMore';
import { adminLayout } from '@/layouts/AdminLayout';
import { cn } from '@/lib/cn';
import { addDays } from '@/lib/days';
import { useDateTime, usePlainDate, useRelativeTime } from '@/lib/format';

import { dayIn, spanOf, whens, wordsOf, type When } from './audit';
import { panel } from './types';

type Entry = {
    id: string;
    action: string;
    actor: string | null;
    /** The connected app the change came through, by its own claim. */
    via?: string | null;
    at: string;
    reason: string | null;
    details: Record<string, unknown> | null;
};
type Filter = { kind: string | null; change: string | null; from: string | null; to: string | null };
type Props = {
    entries: Entry[];
    /** Whether the log holds older entries than the ones sent. */
    more: boolean;
    kinds: string[];
    changes: string[];
    filter: Filter;
    today: string;
    timezone: string;
};

// ADMIN-B70: twenty-five, then Show more.
const PAGE = 25;
// How many entries the server adds each time it is asked for more.
const SENT = 100;

// ADMIN-B16, ported from Enan's AuditLogPage: the log grouped by day, narrowed by kind, by what was
// done and by a span of days. The narrowings combine, and sign-ins show only when asked for.
export default function Audit({ entries, more, kinds, changes, filter, today, timezone }: Props) {
    const t = useTranslations('admin');
    const [when, setWhen] = useState<When>(filter.from || filter.to ? 'custom' : 'any');
    const [shown, setShown] = useState(PAGE);
    const [pending, setPending] = useState(false);
    const option = <V extends string>(value: V, text: string) => ({ value, label: text, text });
    const narrowed = filter.kind || filter.change || filter.from || filter.to;
    const load = (next: Filter, limit: number | null) =>
        router.get(
            '/admin/audit',
            Object.fromEntries(Object.entries({ ...next, limit }).filter((entry) => entry[1] !== null)),
            {
                preserveState: true,
                preserveScroll: true,
                replace: true,
                onStart: () => setPending(true),
                onFinish: () => setPending(false),
            },
        );
    const visit = (next: Filter) => {
        setShown(PAGE);
        load(next, null);
    };
    // Once every entry that was sent is shown, the next ones are asked for.
    const showMore = () => {
        if (shown + PAGE > entries.length && more) {
            load(filter, entries.length + SENT);
        }
        setShown(shown + PAGE);
    };
    const choose = (next: When, custom: [string | null, string | null] = [filter.from, filter.to]) => {
        const [from, to] = spanOf(next, today, custom);

        setWhen(next);
        visit({ ...filter, from, to });
    };

    return (
        <>
            <Head title={t('audit')} />
            <div className="w-full space-y-5">
                <div className="entity-surface flex flex-wrap items-end gap-3 rounded-2xl border border-border/60 bg-bg/50 p-3.5">
                    <div className="min-w-0 w-full sm:flex-1 sm:min-w-52">
                        <ChoiceSelect
                            label={t('auditFilter')}
                            value={filter.kind ?? 'all'}
                            items={['all', ...kinds].map((kind) =>
                                option(kind, t(`auditType_${kind}` as 'auditType_all')),
                            )}
                            onChange={(kind) =>
                                visit({
                                    ...filter,
                                    kind: kind === 'all' ? null : kind,
                                    change: kind === 'sign_in' ? null : filter.change,
                                })
                            }
                        />
                    </div>
                    {filter.kind !== 'sign_in' && (
                        <div className="w-full sm:w-44">
                            <ChoiceSelect
                                label={t('auditChangeFilter')}
                                value={filter.change ?? 'all'}
                                items={['all', ...changes].map((change) =>
                                    option(change, t(`auditChange_${change}` as 'auditChange_all')),
                                )}
                                onChange={(change) => visit({ ...filter, change: change === 'all' ? null : change })}
                            />
                        </div>
                    )}
                    <div className="w-full sm:w-44">
                        <ChoiceSelect
                            label={t('auditWhen')}
                            value={when}
                            items={whens.map((value) => option(value, t(`auditWhen_${value}`)))}
                            onChange={(next) => choose(next)}
                        />
                    </div>
                    {when === 'custom' && (
                        <>
                            <DatePicker
                                label={t('auditFrom')}
                                clearable
                                today={today}
                                value={filter.from}
                                onChange={(from) => choose('custom', [from, filter.to])}
                            />
                            <DatePicker
                                label={t('auditTo')}
                                clearable
                                today={today}
                                value={filter.to}
                                onChange={(to) => choose('custom', [filter.from, to])}
                            />
                        </>
                    )}
                </div>
                {entries.length === 0 ? (
                    <p className="entity-surface rounded-2xl border border-border/60 bg-bg/50 p-8 text-center text-nav font-normal text-text-muted">
                        {t(narrowed ? 'auditNoneOfType' : 'noAudit')}
                    </p>
                ) : (
                    <AuditList entries={entries.slice(0, shown)} today={today} timezone={timezone} />
                )}
                {(entries.length > shown || more) && (
                    <ShowMore
                        shown={Math.min(shown, entries.length)}
                        total={more ? undefined : entries.length}
                        pending={pending}
                        onMore={showMore}
                    />
                )}
            </div>
        </>
    );
}

Audit.layout = adminLayout;

type Counted = Entry & { count: number };

export function AuditList({ entries, today, timezone }: { entries: Entry[]; today: string; timezone: string }) {
    const t = useTranslations('admin');
    const plainDate = usePlainDate();
    const days: { key: string; label: string; rows: Counted[] }[] = [];

    for (const entry of entries) {
        const key = dayIn(timezone, entry.at);
        let day = days.at(-1);

        if (day?.key !== key) {
            const label =
                key === today ? t('auditToday') : key === addDays(today, -1) ? t('auditYesterday') : plainDate(key);

            day = { key, label, rows: [] };
            days.push(day);
        }

        // ADMIN-B43: a run of reorders by one person reads as one line with its count.
        const previous = day.rows.at(-1);

        if (
            previous &&
            entry.action.endsWith('reordered') &&
            previous.action === entry.action &&
            previous.actor === entry.actor &&
            (previous.via ?? null) === (entry.via ?? null)
        ) {
            previous.count += 1;
        } else {
            day.rows.push({ ...entry, count: 1 });
        }
    }

    return (
        <div className="grid gap-6">
            {days.map((day) => (
                <section key={day.key} aria-label={day.label} className="grid gap-2">
                    <h2 className="px-1 text-sm font-semibold text-text-muted">{day.label}</h2>
                    <ul className={panel}>
                        {day.rows.map((row) => (
                            <AuditItem key={row.id} row={row} />
                        ))}
                    </ul>
                </section>
            ))}
        </div>
    );
}

const icons: [RegExp, LucideIcon, 'danger' | 'success' | 'neutral'][] = [
    [/sign_in_failed$/u, ShieldX, 'danger'],
    [/signed_in$/u, LogIn, 'neutral'],
    [/download/u, Download, 'neutral'],
    [/delete|remove|purge|cancel/u, Trash2, 'danger'],
    [/archive/u, Archive, 'neutral'],
    [/restore|undone|reopen|retried/u, RotateCcw, 'neutral'],
    [/complete/u, CircleCheck, 'success'],
    [/reorder|group|promot/u, ArrowUpDown, 'neutral'],
    [/create|saved|added/u, Plus, 'success'],
    [/update|change|link|reset/u, Pencil, 'neutral'],
];

const humanize = (raw: string) => raw.replace(/[._]+/gu, ' ').trim();
const clip = (text: string) => (text.length > 80 ? `${text.slice(0, 80)}…` : text);

const settingNames: Record<string, string> = {
    'workspace.name': 'settingsName',
    'workspace.principal_person_id': 'settingsPrincipal',
    'workspace.default_locale': 'settingsLanguage',
    'workspace.timezone': 'settingsTimezone',
    'workspace.arabic_numerals': 'settingsNumerals',
    'workspace.wallpaper': 'wallpaper',
    'workspace.palette': 'settingsPalette',
    'workspace.glow': 'settingsGlow',
    'workspace.accent': 'settingsAccent',
    'retention.trash_days': 'settingsTrashDays',
    'retention.backup_count': 'settingsBackupCount',
    'kpis.status_thresholds': 'settingsKpis',
    'tasks.default_view': 'settingsDefaultView',
    'mcp.enabled': 'connectorEnabled',
    'mcp.read_only': 'connectorReadOnly',
};

function useSentence(row: Counted): ReactNode {
    const t = useTranslations('admin');
    // A key is looked up only once the catalog is known to hold it, so an action added later shows its own name.
    const messages = useMessages();
    const catalog = (messages.admin ?? {}) as Record<string, string>;
    const word = (key: string | null, raw: string) => (key && key in catalog ? t(key as 'audit') : humanize(raw));
    const { subject, verb, actionKey, entityKey } = wordsOf(row.action);
    const details = row.details ?? {};

    if (subject === 'session') {
        const method = typeof details.method === 'string' ? details.method : 'other';

        return t(verb === 'signed_in' ? 'auditSignedIn' : 'auditSignInFailed', { method });
    }

    // A change the original has no word for is said as the record's own history says it.
    const activity = ((messages.common as { activity?: Record<string, unknown> } | undefined)?.activity ?? {})[verb];
    const action =
        !actionKey && typeof activity === 'string' ? activity : word(actionKey && `auditAction_${actionKey}`, verb);
    const entity = word(`auditEntity_${entityKey}`, subject);
    const named = [details.title, details.name, details._name, details.key].find((one) => typeof one === 'string') as
        | string
        | undefined;
    const settingName = named ? settingNames[named] : undefined;

    return (
        <>
            {row.count > 1
                ? t('auditEventMany', { action, entity, count: row.count })
                : t('auditEvent', { action, entity })}
            {named && (
                <>
                    {' '}
                    <bdi dir="auto" className="text-text-muted">
                        {settingName ? t(settingName as 'audit') : clip(named)}
                    </bdi>
                </>
            )}
        </>
    );
}

export function AuditItem({ row }: { row: Counted }) {
    const t = useTranslations('admin');
    const relative = useRelativeTime();
    const dateTime = useDateTime();
    const found = icons.find(([pattern]) => pattern.test(row.action));
    const Icon = found?.[1] ?? Activity;
    const tone = found?.[2] ?? 'neutral';
    const sentence = useSentence(row);
    // ADMIN-B72: a failed sign-in has no member; the address that was tried stands in for one.
    const who = row.actor ?? (typeof row.details?.email === 'string' ? row.details.email : null);

    return (
        <li className="flex items-start gap-3 px-4 py-3 transition-colors hover:bg-text/[0.02]">
            <span
                className={cn(
                    'mt-0.5 flex size-10 shrink-0 items-center justify-center rounded-xl',
                    tone === 'danger' && 'bg-danger/12 text-danger',
                    tone === 'success' && 'bg-success/12 text-success',
                    tone === 'neutral' && 'bg-accent/10 text-accent',
                )}
            >
                <Icon className="size-5" aria-hidden={true} />
            </span>
            <span className="grid min-w-0 flex-1 gap-1">
                <span className="text-base leading-relaxed">{sentence}</span>
                <AuditDiff changes={changesOf(row.details)} />
                <span className="text-sm font-normal text-text-muted">
                    <bdi>{who ?? t('auditSystem')}</bdi>
                    {row.via && (
                        <>
                            {' · '}
                            <bdi>{t('auditVia', { app: row.via })}</bdi>
                        </>
                    )}
                    {' · '}
                    <time dateTime={row.at} title={dateTime(row.at)}>
                        {relative(row.at)}
                    </time>
                </span>
                {row.reason && (
                    <span dir="auto" className="text-sm font-normal text-text-muted">
                        {row.reason}
                    </span>
                )}
            </span>
        </li>
    );
}
