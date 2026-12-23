import { Head, router } from '@inertiajs/react';
import { AlertCircle, CheckCircle2, Clock, ListTodo, LoaderCircle, Mic, NotebookPen, Sparkles } from 'lucide-react';
import { useCallback, useEffect, useMemo, useState, useSyncExternalStore, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import type {
    AssigneeOption,
    CommentTargetOption,
    CommitteeOption,
    KpiOption,
} from '@/components/ai/ProposalReviewPanel';
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/Dialog';
import { useNotice, useUndoToast } from '@/components/Toast';
import { useBreakpoint } from '@/entity/adapter/useBreakpoint';
import { EntityList } from '@/entity/core/EntityList';
import { EntityNotFound } from '@/entity/core/EntityStates';
import { EntitySurface } from '@/entity/core/EntitySurface';
import { EntityToolbar, RailCreate, narrowed } from '@/entity/core/EntityToolbar';
import { EntityViewSummary, EntityViews } from '@/entity/core/EntityViews';
import type { ListPatch, ListState, View } from '@/entity/core/types';
import { AppShell, ShellTitle, useShellPoll } from '@/layouts/AppShell';
import { useVoiceCapture } from '@/layouts/voice-capture';
import { deleteVoiceCapture, type VoiceCaptureView } from '@/lib/voice-upload-client';

import { VoiceDetail } from './VoiceDetail';
import { isVoiceProcessing, voiceCaptureHeading, VoiceRow } from './VoiceRow';

type Props = {
    captures: VoiceCaptureView[];
    people: AssigneeOption[];
    committees?: CommitteeOption[];
    kpis?: KpiOption[];
    comment_targets?: CommentTargetOption[];
    tags?: string[];
    today: string;
    selected: string | null;
};

type VoiceViewId = 'all' | 'review' | 'processing' | 'failed' | 'done';

function matchesView(capture: VoiceCaptureView, view: VoiceViewId): boolean {
    const { status } = capture;
    const hasPending = (capture.proposals ?? []).some((item) => item.status === 'pending');
    const isTranscriptDone = status === 'ready' && capture.mode === 'transcript' && !hasPending;

    switch (view) {
        case 'review':
            return (status === 'ready' || status === 'partially_reviewed') && !isTranscriptDone;
        case 'processing':
            return isVoiceProcessing(status);
        case 'failed':
            return status === 'failed' || status === 'cancelled';
        case 'done':
            return status === 'completed' || status === 'expired' || isTranscriptDone;
        default:
            return true;
    }
}

function matchesSearch(capture: VoiceCaptureView, query: string): boolean {
    const needle = query.trim().toLowerCase();
    if (!needle) {
        return true;
    }
    if (capture.transcript?.toLowerCase().includes(needle)) {
        return true;
    }
    return (capture.proposals ?? []).some((proposal) => {
        const title = typeof proposal.payload.title === 'string' ? proposal.payload.title : '';
        const content = typeof proposal.payload.content === 'string' ? proposal.payload.content : '';
        return title.toLowerCase().includes(needle) || content.toLowerCase().includes(needle);
    });
}

function syncCaptureQuery(id: string | null) {
    if (typeof window === 'undefined') {
        return;
    }
    const url = new URL(window.location.href);
    if (id) {
        url.searchParams.set('capture', id);
    } else {
        url.searchParams.delete('capture');
    }
    window.history.replaceState(window.history.state, '', url.toString());
}

// Survives Inertia navigation during the 8-second Undo window so returning to /voice
// keeps the deleted recording hidden until either Undo or commit completes, and flushes
// cleanly on pagehide if the tab closes before the toast expires.
const pendingDeletes = new Set<string>();
const deleteSubscribers = new Set<() => void>();
let pendingDeletesSnapshot: ReadonlySet<string> = new Set();
let pageHideAttached = false;

function notifyPendingDeletes() {
    pendingDeletesSnapshot = new Set(pendingDeletes);
    for (const listener of deleteSubscribers) {
        listener();
    }
}

function subscribePendingDeletes(listener: () => void) {
    attachPageHideFlush();
    deleteSubscribers.add(listener);
    return () => {
        deleteSubscribers.delete(listener);
    };
}

function getPendingDeletesSnapshot(): ReadonlySet<string> {
    return pendingDeletesSnapshot;
}

function attachPageHideFlush() {
    if (pageHideAttached || typeof window === 'undefined') {
        return;
    }
    pageHideAttached = true;
    window.addEventListener('pagehide', () => {
        for (const id of pendingDeletes) {
            pendingDeletes.delete(id);
            void deleteVoiceCapture(id, { keepalive: true }).catch(() => undefined);
        }
    });
}

export default function VoiceInbox({
    captures,
    people,
    committees = [],
    kpis = [],
    comment_targets = [],
    tags = [],
    today,
    selected,
}: Props) {
    const t = useTranslations('voice');
    const common = useTranslations('common');
    const notice = useNotice();
    const undoToast = useUndoToast();
    const desktop = useBreakpoint();
    const voice = useVoiceCapture();

    const [view, setView] = useState<VoiceViewId>('all');
    const [searchQuery, setSearchQuery] = useState('');
    const [openId, setOpenId] = useState<string | null>(() => selected);
    const [filtersOpen, setFiltersOpen] = useState(false);
    const hiddenIds = useSyncExternalStore(
        subscribePendingDeletes,
        getPendingDeletesSnapshot,
        getPendingDeletesSnapshot,
    );

    // Fold captures into the shell's 60-second poll.
    useShellPoll(useCallback(() => ({ only: ['captures'] }), []));

    // Sync deep-link selection when arriving from a notification or "Review in Voice Inbox".
    useEffect(() => {
        if (selected) {
            setOpenId(selected);
        }
    }, [selected]);

    // Fast live polling while any capture is transcribing or planning.
    const hasProcessing = useMemo(() => captures.some((item) => isVoiceProcessing(item.status)), [captures]);
    useEffect(() => {
        if (!hasProcessing) {
            return;
        }
        const timer = window.setInterval(() => {
            router.reload({ only: ['captures', 'nav'], async: true });
        }, 2500);
        return () => window.clearInterval(timer);
    }, [hasProcessing]);

    const liveCaptures = useMemo(() => captures.filter((item) => !hiddenIds.has(item.id)), [captures, hiddenIds]);

    const allCommentTargets = useMemo<CommentTargetOption[]>(
        () => [
            ...comment_targets,
            ...kpis.map((kpi) => ({ entity_type: 'kpi' as const, id: kpi.id, label: kpi.name })),
        ],
        [comment_targets, kpis],
    );

    const searchedCaptures = useMemo(
        () => liveCaptures.filter((item) => matchesSearch(item, searchQuery)),
        [liveCaptures, searchQuery],
    );

    const counts = useMemo<Record<string, number>>(
        () => ({
            all: searchedCaptures.length,
            review: searchedCaptures.filter((item) => matchesView(item, 'review')).length,
            processing: searchedCaptures.filter((item) => matchesView(item, 'processing')).length,
            failed: searchedCaptures.filter((item) => matchesView(item, 'failed')).length,
            done: searchedCaptures.filter((item) => matchesView(item, 'done')).length,
        }),
        [searchedCaptures],
    );

    const visibleCaptures = useMemo(
        () => searchedCaptures.filter((item) => matchesView(item, view)),
        [searchedCaptures, view],
    );

    const views = useMemo<View[]>(
        () => [
            {
                id: 'all',
                label: t('inbox.filters.all'),
                icon: Mic,
                section: t('inbox.sectionOverview'),
            },
            {
                id: 'review',
                label: t('inbox.filters.review'),
                icon: Sparkles,
                tone: 'caution',
                section: t('inbox.sectionOverview'),
            },
            {
                id: 'processing',
                label: t('inbox.filters.processing'),
                icon: LoaderCircle,
                section: t('inbox.sectionOverview'),
            },
            {
                id: 'failed',
                label: t('inbox.filters.failed'),
                icon: AlertCircle,
                tone: 'danger',
                section: t('inbox.sectionOverview'),
            },
            {
                id: 'done',
                label: t('inbox.filters.done'),
                icon: CheckCircle2,
                tone: 'positive',
                separated: true,
                section: t('inbox.sectionArchive'),
            },
        ],
        [t],
    );

    const openCapture = useMemo(
        () => (openId ? (liveCaptures.find((item) => item.id === openId) ?? null) : null),
        [liveCaptures, openId],
    );

    const handleDeleteCapture = useCallback(
        (id: string) => {
            if (pendingDeletes.has(id)) {
                return;
            }
            pendingDeletes.add(id);
            notifyPendingDeletes();
            setOpenId((current) => (current === id ? null : current));
            syncCaptureQuery(null);

            undoToast({
                message: t('inbox.deletedNotice'),
                labels: { undo: common('undo'), failed: common('error') },
                undo: async () => {
                    pendingDeletes.delete(id);
                    notifyPendingDeletes();
                },
                onCommit: () => {
                    if (!pendingDeletes.has(id)) {
                        return;
                    }
                    void deleteVoiceCapture(id)
                        .then(() => {
                            const onVoice =
                                typeof window !== 'undefined' && window.location.pathname.startsWith('/voice');
                            const release = () => {
                                pendingDeletes.delete(id);
                                notifyPendingDeletes();
                            };
                            router.reload({
                                only: onVoice ? ['captures', 'nav'] : ['nav'],
                                async: true,
                                onFinish: release,
                            });
                        })
                        .catch(() => {
                            pendingDeletes.delete(id);
                            notifyPendingDeletes();
                            notice(common('error'));
                        });
                },
            });
        },
        [common, notice, t, undoToast],
    );

    const handleOpen = useCallback((id: string) => {
        setOpenId(id);
        syncCaptureQuery(id);
    }, []);

    const handleClose = useCallback(() => {
        setOpenId(null);
        syncCaptureQuery(null);
    }, []);

    const handleCreate = useCallback(() => {
        voice?.open();
    }, [voice]);

    const handleClear = useCallback(() => {
        setView('all');
        setSearchQuery('');
    }, []);

    const handleChange = useCallback((patch: ListPatch) => {
        if (patch.view !== undefined) {
            setView(patch.view as VoiceViewId);
        }
        if (patch.q !== undefined) {
            setSearchQuery(patch.q);
        }
    }, []);

    // Keyboard row navigation (j / k) inside EntitySurface.
    const move = useCallback(
        (step: -1 | 1) => {
            if (visibleCaptures.length === 0) {
                return;
            }
            if (!openId) {
                handleOpen(step === 1 ? visibleCaptures[0].id : visibleCaptures[visibleCaptures.length - 1].id);
                return;
            }
            const idx = visibleCaptures.findIndex((item) => item.id === openId);
            if (idx === -1) {
                handleOpen(visibleCaptures[0].id);
                return;
            }
            const next = visibleCaptures[idx + step];
            if (next) {
                handleOpen(next.id);
            }
        },
        [visibleCaptures, openId, handleOpen],
    );

    const listState: ListState = { view, sort: '', q: searchQuery, facets: {} };
    const isNarrowed = narrowed(listState);
    const vacant = liveCaptures.length === 0;
    const createLabel = t('newRecording');

    const viewProps = {
        views,
        counts,
        current: view,
        choose: (next: string) => {
            setFiltersOpen(false);
            setView(next as VoiceViewId);
        },
    };

    return (
        <>
            <Head title={t('inbox.title')} />
            <ShellTitle after={!desktop && <EntityViewSummary {...viewProps} open={() => setFiltersOpen(true)} />}>
                {t('inbox.title')}
            </ShellTitle>

            <EntitySurface
                module="voice"
                panel={openId}
                desktop={desktop}
                close={handleClose}
                rows={visibleCaptures.length}
                create={handleCreate}
                clear={handleClear}
                narrowed={isNarrowed}
                move={move}
                rail={
                    <>
                        <RailCreate create={handleCreate} label={createLabel} />
                        <EntityViews {...viewProps} />
                    </>
                }
                toolbar={
                    <EntityToolbar
                        state={listState}
                        createLabel={createLabel}
                        searchLabel={t('inbox.searchList')}
                        sorts={[]}
                        covered={openId !== null}
                        change={handleChange}
                        clear={handleClear}
                        create={handleCreate}
                        openFilters={() => setFiltersOpen(true)}
                        facets={false}
                    />
                }
                list={
                    <EntityList<VoiceCaptureView>
                        items={visibleCaptures}
                        current={openId}
                        row={(capture) => <VoiceRow capture={capture} />}
                        name={(capture) => voiceCaptureHeading(capture, t(`modes.${capture.mode}`))}
                        narrowed={isNarrowed && !vacant}
                        open={handleOpen}
                        create={handleCreate}
                        clear={handleClear}
                        empty={{
                            icon: Mic,
                            around: [Sparkles, NotebookPen, ListTodo, Clock],
                            title: t('inbox.emptyTitle'),
                            description: t('inbox.emptyDescription'),
                            action: t('startRecording'),
                        }}
                    />
                }
            >
                {openCapture ? (
                    <VoiceDetail
                        key={openCapture.id}
                        capture={openCapture}
                        people={people}
                        committees={committees}
                        kpis={kpis}
                        commentTargets={allCommentTargets}
                        tags={tags}
                        today={today}
                        onClose={handleClose}
                        onDelete={handleDeleteCapture}
                    />
                ) : (
                    <EntityNotFound close={handleClose} />
                )}
            </EntitySurface>

            <Dialog open={filtersOpen} onOpenChange={setFiltersOpen}>
                <DialogContent sheet={true} closeLabel={common('close')}>
                    <DialogTitle>{common('filter')}</DialogTitle>
                    <DialogDescription>{common('filterDescription')}</DialogDescription>
                    <EntityViews {...viewProps} />
                </DialogContent>
            </Dialog>
        </>
    );
}

VoiceInbox.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;
