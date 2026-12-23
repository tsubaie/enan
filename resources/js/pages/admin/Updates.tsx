import { Head, router } from '@inertiajs/react';
import { CircleCheck, Download, LoaderCircle, RefreshCw, TriangleAlert } from 'lucide-react';
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { useTranslations } from 'use-intl';

import { ShowMore } from '@/components/ShowMore';
import { Button } from '@/components/Button';
import { MarkdownView } from '@/components/markdown/MarkdownView';
import { adminLayout } from '@/layouts/AdminLayout';
import { cn } from '@/lib/cn';
import { useDateTime, useRelativeTime } from '@/lib/format';

import { useWrite } from './write';

type Image = { id: string; version?: string; revision?: string };
type Step = 'backup' | 'switch' | 'verify';
type Release = { version: string; published_at: string | null; html?: string };
type ReleaseNotes = { url: string; releases?: Release[]; commits?: string[]; truncated: boolean };
type Status = {
    state: 'checking' | 'checked' | 'available' | 'updating' | 'updated' | 'rolled_back' | 'rollback_failed' | '';
    step?: Step;
    running: Image | null;
    candidate: Image | null;
    release_notes?: ReleaseNotes;
    error?: string;
    backup?: string;
    restore_command?: string;
    log?: string;
    started_at: string | null;
    finished_at: string | null;
    last_check_at: string | null;
    interval_seconds: number;
};
type UpdateEvent = {
    at: string;
    image: Image | null;
    event: 'requested' | 'updated' | 'rolled_back' | 'rollback_failed' | 'backup_failed';
    actor: string | null;
};
type Props = { update: Status | null; history: UpdateEvent[] };

const steps: Step[] = ['backup', 'switch', 'verify'];
// Where the bar starts and stops for each step, so it moves on while the updater works.
const bands: Record<Step, [number, number]> = { backup: [8, 40], switch: [40, 70], verify: [70, 95] };
// The updater reads requests every five seconds; a minute without an answer means it is not there.
const NO_ANSWER_MS = 60_000;

const box = 'entity-surface rounded-2xl border border-border/60 bg-bg/50 p-5';

/** What a version is called: its release, else the start of its image id. */
function named(image: Image | null | undefined, unknown: string) {
    return image?.version ?? image?.id.replace('sha256:', '').slice(0, 12) ?? unknown;
}

// ADMIN-B56 to ADMIN-B59: the running version, a new one with Install now, and while it installs the
// same progress bar as a backup; when it finishes, a note to reload the page onto the new version.
export default function Updates({ update, history }: Props) {
    const t = useTranslations('admin');
    const dateTime = useDateTime();
    const relative = useRelativeTime();
    const { send, pending } = useWrite();
    const [status, setStatus] = useState(update);
    // What this page asked for, and when: the poll runs until the updater has answered it.
    const [asked, setAsked] = useState<{
        what: 'check' | 'install';
        at: number;
        previousCheck: string | null;
    } | null>(null);
    const [reconnecting, setReconnecting] = useState(false);
    const [noAnswer, setNoAnswer] = useState(false);
    const [progress, setProgress] = useState(0);
    // Set once this page saw an update under way, so its end is announced here and not on a later visit.
    const watched = useRef(update?.state === 'updating');
    // The finish the history already shows, so each new outcome reloads it once.
    const shownFinish = useRef(update?.finished_at);
    const askedRef = useRef(asked);
    askedRef.current = asked;

    const updating = status?.state === 'updating' || asked?.what === 'install';
    const finished = watched.current && status?.state === 'updated';
    const polling = updating || asked !== null;

    useEffect(() => {
        if (!polling) {
            return;
        }

        let cancelled = false;
        let timer: number | undefined;
        let controller: AbortController | null = null;

        const pollOnce = async () => {
            controller = new AbortController();

            try {
                const response = await fetch('/admin/updates/status', {
                    headers: { Accept: 'application/json' },
                    signal: controller.signal,
                });
                // While the new version starts, the proxy answers in its place.
                if (!response.ok) {
                    throw new Error(String(response.status));
                }
                const next = (await response.json()) as Status | null;
                if (cancelled) {
                    return;
                }
                setReconnecting(false);
                setStatus(next);
                if (next?.finished_at && next.finished_at !== shownFinish.current) {
                    shownFinish.current = next.finished_at;
                    router.reload({ only: ['history'] });
                }
                if (next?.state === 'updating') {
                    watched.current = true;
                }

                const current = askedRef.current;
                if (current) {
                    const answered =
                        current.what === 'check'
                            ? Boolean(next?.last_check_at && next.last_check_at !== current.previousCheck)
                            : Boolean(next && next.state !== 'available');

                    if (answered) {
                        setNoAnswer(false);
                        setAsked(null);
                    } else if (Date.now() - current.at > NO_ANSWER_MS) {
                        setNoAnswer(true);
                        setAsked(null);
                    }
                }
            } catch {
                if (!cancelled) {
                    setReconnecting(true);
                }
            } finally {
                if (!cancelled) {
                    timer = window.setTimeout(() => void pollOnce(), 1500);
                }
            }
        };

        timer = window.setTimeout(() => void pollOnce(), 1500);

        return () => {
            cancelled = true;
            controller?.abort();
            if (timer !== undefined) {
                window.clearTimeout(timer);
            }
        };
    }, [polling]);

    // Smoothly advance the bar inside the current step's band, as the backup bar does.
    useEffect(() => {
        if (!updating) {
            return;
        }
        const [from, to] = bands[status?.step ?? 'backup'];
        setProgress((current) => Math.max(current, status?.step ? from : 3));
        const tick = window.setInterval(() => {
            setProgress((current) =>
                current < to ? Math.min(to, current + Math.max(0.4, (to - current) * 0.06)) : to,
            );
        }, 400);

        return () => window.clearInterval(tick);
    }, [updating, status?.step]);

    const ask = (what: 'check' | 'install') => {
        setNoAnswer(false);
        setAsked({ what, at: Date.now(), previousCheck: status?.last_check_at ?? null });
        const fail = () => setAsked(null);
        if (what === 'install' && status?.candidate) {
            watched.current = true;
            setProgress(3);
            send({ url: '/admin/updates', method: 'post', data: { id: status.candidate.id }, fail });
        } else {
            send({ url: '/admin/updates/check', method: 'post', fail });
        }
    };

    if (!status) {
        return (
            <>
                <Head title={t('updates')} />
                <Notice
                    title={t('updaterNotRunning')}
                    body={t('updaterNotRunningHelp')}
                    command="docker compose up -d updater"
                />
                <UpdateHistory history={history} />
            </>
        );
    }

    const unknown = t('updateVersionUnknown');
    const stalled =
        status.last_check_at !== null &&
        Date.now() - Date.parse(status.last_check_at) > 3 * status.interval_seconds * 1000;
    const stepIndex = status.step ? steps.indexOf(status.step) : -1;

    return (
        <>
            <Head title={t('updates')} />
            <div className="grid w-full gap-5">
                {stalled && (
                    <Notice
                        title={t('updaterStalled')}
                        body={t('updaterStalledHelp')}
                        command="docker compose logs --tail 50 updater"
                    />
                )}

                {updating && (
                    <div
                        role="status"
                        className="grid gap-2.5 rounded-2xl border border-accent/25 bg-accent/[0.06] p-4"
                    >
                        <div className="flex items-center justify-between gap-3 text-xs font-medium">
                            <span className="flex items-center gap-2 text-accent">
                                <LoaderCircle
                                    className="size-4 shrink-0 animate-spin motion-reduce:animate-none"
                                    aria-hidden={true}
                                />
                                {status.step ? t(`updateProgress_${status.step}`) : t('updateInstallStarting')}
                            </span>
                            <span className="text-text-muted tabular-nums">{Math.round(progress)}%</span>
                        </div>
                        <div className="h-1.5 w-full overflow-hidden rounded-full bg-text/[0.08]">
                            <div
                                className="h-full rounded-full bg-accent transition-[width] duration-300 ease-out"
                                style={{ width: `${progress}%` }}
                            />
                        </div>
                        {status.step && (
                            <p className="text-sm text-text-muted">
                                {t('updateStepProgress', { current: stepIndex + 1, total: steps.length })} ·{' '}
                                {t(`updateProgressDetail_${status.step}`)}
                            </p>
                        )}
                        {reconnecting && <p className="text-sm text-text-muted">{t('updateReconnectingNotice')}</p>}
                    </div>
                )}

                {finished && (
                    <div
                        role="status"
                        className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-success/30 bg-success/[0.08] p-4"
                    >
                        <span className="grid gap-0.5">
                            <span className="flex items-center gap-2 text-base font-medium text-success">
                                <CircleCheck className="size-4 shrink-0" aria-hidden={true} />
                                {t('updateCompletedTitle')}
                            </span>
                            <span className="text-sm text-text-muted">
                                {t('updateCompletedRunning')} <bdi dir="ltr">{named(status.running, unknown)}</bdi>
                            </span>
                        </span>
                        <Button
                            size="sm"
                            className="h-8 rounded-full px-3.5 text-xs"
                            onClick={() => window.location.reload()}
                        >
                            {t('updateReloadPage')}
                        </Button>
                    </div>
                )}

                {!updating && status.state === 'available' && status.candidate && (
                    <section className={cn(box, 'border-accent/30')}>
                        <h2 className="flex items-center gap-2 text-base font-medium">
                            <Download className="size-4 text-accent" aria-hidden={true} />
                            {t('updateAvailableTitle')}
                        </h2>
                        <p className="mt-1 text-sm text-text-muted">
                            {t('updateCandidate')} <bdi dir="ltr">{named(status.candidate, unknown)}</bdi>
                        </p>
                        <p className="mt-2 text-sm leading-relaxed text-text-muted">{t('updateAvailableHelp')}</p>
                        <Button
                            size="sm"
                            className="mt-4 h-8 rounded-full px-3.5 text-xs"
                            disabled={pending}
                            onClick={() => ask('install')}
                        >
                            {t('updateInstallNow')}
                        </Button>
                        {status.release_notes && (
                            // Keyed, so the notes of a newer image start folded again.
                            <WhatsNew key={status.candidate.id} notes={status.release_notes} />
                        )}
                    </section>
                )}

                {!updating && (status.state === 'rolled_back' || status.state === 'rollback_failed') && (
                    <section className={cn(box, 'border-danger/30')}>
                        <h2 className="flex items-center gap-2 text-base font-medium text-danger">
                            <TriangleAlert className="size-4" aria-hidden={true} />
                            {status.state === 'rolled_back'
                                ? t('updateOutcomeRolledBack')
                                : t('updateOutcomeRollbackFailed')}
                        </h2>
                        {status.step && (
                            <p className="mt-1 text-sm text-text-muted">
                                {t('updateFailedAt', { step: t(`updateStep_${status.step}`) })}
                            </p>
                        )}
                        {status.error && (
                            <pre className="mt-2 text-xs whitespace-pre-wrap text-text-muted">{status.error}</pre>
                        )}
                        {status.state === 'rolled_back' && status.step !== 'backup' && (
                            <p className="mt-2 text-sm leading-relaxed text-text-muted">{t('updateRolledBackHelp')}</p>
                        )}
                        {status.restore_command && status.step !== 'backup' && (
                            <>
                                <p className="mt-2 text-sm text-text-muted">{t('updateRestoreHelp')}</p>
                                <Command>{status.restore_command}</Command>
                            </>
                        )}
                        {status.log && (
                            <details className="mt-3 text-xs">
                                <summary className="cursor-pointer text-text-muted">{t('updateLog')}</summary>
                                <Command>{status.log}</Command>
                            </details>
                        )}
                    </section>
                )}

                <section className={box}>
                    <dl className="grid gap-3 text-sm sm:grid-cols-3">
                        <div>
                            <dt className="text-sm text-text-muted">{t('updateRunning')}</dt>
                            <dd className="mt-0.5 font-medium">
                                <bdi dir="ltr">{named(status.running, unknown)}</bdi>
                            </dd>
                        </div>
                        <div>
                            <dt className="text-sm text-text-muted">{t('updateLastCheck')}</dt>
                            <dd className="mt-0.5">
                                {status.last_check_at ? (
                                    <time dateTime={status.last_check_at} title={dateTime(status.last_check_at)}>
                                        {relative(status.last_check_at)}
                                    </time>
                                ) : (
                                    t('updateNever')
                                )}
                            </dd>
                        </div>
                        <div>
                            <dt className="text-sm text-text-muted">{t('updateLastResult')}</dt>
                            <dd className="mt-0.5">
                                {status.state ? t(`updateState_${status.state}`) : t('updateNever')}
                            </dd>
                        </div>
                    </dl>
                    {status.state !== 'rolled_back' && status.state !== 'rollback_failed' && status.error && (
                        <p className="mt-3 text-xs text-danger">{status.error}</p>
                    )}
                    <div className="mt-4 flex flex-wrap items-center gap-3">
                        <Button
                            size="sm"
                            variant="outline"
                            className="h-8 rounded-full px-3.5 text-xs"
                            disabled={pending || polling}
                            onClick={() => ask('check')}
                        >
                            <RefreshCw
                                className={cn(
                                    'size-4',
                                    asked?.what === 'check' && 'animate-spin motion-reduce:animate-none',
                                )}
                                aria-hidden={true}
                            />
                            {t('updateCheckNow')}
                        </Button>
                        {asked?.what === 'check' && (
                            <span role="status" className="text-sm text-text-muted">
                                {t('updateWaiting_check')}
                            </span>
                        )}
                    </div>
                    {noAnswer && <p className="mt-3 text-sm text-text-muted">{t('updateNoAnswer')}</p>}
                </section>
            </div>
            <UpdateHistory history={history} />
        </>
    );
}

Updates.layout = adminLayout;

// ADMIN-B79: what changed, folded when it is long so Install now stays in view.
function WhatsNew({ notes }: { notes: ReleaseNotes }) {
    const t = useTranslations('admin');
    const [open, setOpen] = useState(false);
    const releases = notes.releases ?? [];
    const commits = notes.commits ?? [];
    const content = useRef<HTMLDivElement>(null);
    const [long, setLong] = useState(false);

    // Measured, because how much fits depends on the screen. Opened notes keep their answer.
    useLayoutEffect(() => {
        const measure = () => {
            const box = content.current;

            if (box && !open) {
                setLong(box.scrollHeight > box.clientHeight);
            }
        };

        measure();
        window.addEventListener('resize', measure);

        return () => window.removeEventListener('resize', measure);
    }, [notes, open]);

    return (
        <div className="mt-4 border-t border-border/60 pt-4">
            <h3 className="text-sm font-medium">{t('updateWhatsNew')}</h3>
            {!releases.length && !commits.length && (
                <p className="mt-1 text-sm text-text-muted">{t('updateNotesUnavailable')}</p>
            )}
            <div
                ref={content}
                className={cn('mt-2 grid gap-3 text-sm', !open && 'max-h-48 overflow-hidden')}
                // A link below the fold must not take the keyboard out of sight.
                onFocus={() => setOpen(true)}
            >
                {releases.map(({ version, html }) => (
                    <div key={version}>
                        {releases.length > 1 && (
                            <h4 className="font-medium">
                                <bdi dir="ltr">{version}</bdi>
                            </h4>
                        )}
                        <MarkdownView source="" html={html ?? ''} />
                    </div>
                ))}
                {commits.length > 0 && (
                    <ul className="grid list-disc gap-1 ps-5 text-text-muted">
                        {commits.map((title, index) => (
                            <li key={index} dir="auto">
                                {title}
                            </li>
                        ))}
                    </ul>
                )}
            </div>
            {notes.truncated && <p className="mt-2 text-sm text-text-muted">{t('updateNotesTruncated')}</p>}
            <div className="mt-2 flex flex-wrap items-center gap-4 text-sm">
                {long && (
                    <button type="button" className="text-accent" aria-expanded={open} onClick={() => setOpen(!open)}>
                        {open ? t('updateNotesLess') : t('updateNotesMore')}
                    </button>
                )}
                <a className="text-accent" href={notes.url} target="_blank" rel="noopener noreferrer">
                    {t('updateNotesOnGitHub')}
                </a>
            </div>
        </div>
    );
}

function Notice({ title, body, command }: { title: string; body: string; command: string }) {
    return (
        <section className={cn(box, 'w-full')}>
            <h2 className="flex items-center gap-2 text-base font-medium">
                <TriangleAlert className="size-4 text-warning" aria-hidden={true} />
                {title}
            </h2>
            <p className="mt-1.5 text-sm leading-relaxed text-text-muted">{body}</p>
            <Command>{command}</Command>
        </section>
    );
}

function Command({ children }: { children: string }) {
    return (
        <pre
            dir="ltr"
            className="mt-2 overflow-x-auto rounded-xl bg-text/[0.05] px-3 py-2 text-start font-mono text-xs whitespace-pre-wrap"
        >
            {children}
        </pre>
    );
}

const eventStyles: Record<UpdateEvent['event'], string> = {
    requested: 'bg-surface-raised text-text-muted',
    updated: 'bg-success-soft text-success',
    rolled_back: 'bg-warning-soft text-warning',
    rollback_failed: 'bg-danger-soft text-danger',
    backup_failed: 'bg-danger-soft text-danger',
};

export function UpdateHistory({ history }: Pick<Props, 'history'>) {
    const t = useTranslations('admin');
    const dateTime = useDateTime();
    const [shown, setShown] = useState(10);
    return (
        <section className="mt-8 grid gap-3" aria-labelledby="update-history">
            <h2 className="text-heading font-medium" id="update-history">
                {t('updateHistory')}
            </h2>
            {history.length > 0 && <p className="text-sm text-text-muted">{t('updateHistoryHint')}</p>}
            <div className="entity-surface overflow-hidden rounded-2xl border">
                <table className="w-full table-fixed text-start text-sm" aria-labelledby="update-history">
                    <thead className="bg-surface-raised text-text-muted max-sm:sr-only">
                        <tr>
                            {[
                                t('updateHistoryDate'),
                                t('updateHistoryVersion'),
                                t('updateHistoryEvent'),
                                t('updateHistoryBy'),
                            ].map((label) => (
                                <th key={label} scope="col" className="px-4 py-3 text-start font-medium">
                                    {label}
                                </th>
                            ))}
                        </tr>
                    </thead>
                    <tbody className="divide-y divide-border">
                        {history.slice(0, shown).map(({ at, event, image, actor }, index) => (
                            <tr
                                key={at + event + index}
                                className="hover:bg-surface-raised max-sm:grid max-sm:grid-cols-2 max-sm:items-center max-sm:gap-y-3 max-sm:py-4 [&>td]:px-4 sm:[&>td]:py-4"
                            >
                                <td>
                                    <time dateTime={at} className="text-text-muted tabular-nums">
                                        {dateTime(at)}
                                    </time>
                                </td>
                                <td>
                                    <bdi dir="ltr" className="font-mono wrap-anywhere" title={image?.id}>
                                        {named(image, t('updateVersionUnknown'))}
                                    </bdi>
                                </td>
                                <td>
                                    <span
                                        className={cn(
                                            'inline-flex rounded-full px-2.5 py-1 text-meta font-medium',
                                            eventStyles[event],
                                        )}
                                    >
                                        {t(`updateEvent_${event}`)}
                                    </span>
                                </td>
                                <td>
                                    <bdi>
                                        {event === 'requested'
                                            ? (actor ?? t('updateHistoryUnknown'))
                                            : t('updateHistoryService')}
                                    </bdi>
                                </td>
                            </tr>
                        ))}
                        {!history.length && (
                            <tr>
                                <td colSpan={4} className="p-6 text-center text-text-muted">
                                    {t('updateHistoryEmpty')}
                                </td>
                            </tr>
                        )}
                    </tbody>
                </table>
                {history.length > shown && (
                    <ShowMore
                        pending={false}
                        shown={shown}
                        total={history.length}
                        onMore={() => setShown(shown + 10)}
                    />
                )}
            </div>
        </section>
    );
}
