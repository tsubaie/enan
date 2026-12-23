import { router } from '@inertiajs/react';
import {
    AlertCircle,
    AlertTriangle,
    ArrowUpRight,
    CalendarDays,
    Check,
    CheckSquare,
    Clock,
    Copy,
    Landmark,
    Link2,
    MessageSquare,
    Mic,
    NotebookPen,
    Pencil,
    RotateCcw,
    Sparkles,
    Tag,
    Target,
    Trash2,
} from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslations } from 'use-intl';

import {
    ProposalReviewPanel,
    type AssigneeOption,
    type CommentTargetOption,
    type CommitteeOption,
    type KpiOption,
    type ProposalCard,
} from '@/components/ai/ProposalReviewPanel';
import { Button } from '@/components/Button';
import { MenuItem } from '@/components/Menu';
import { Property, PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { Segmented } from '@/components/Segmented';
import { Textarea } from '@/components/Textarea';
import { useNotice } from '@/components/Toast';
import { VoiceProgressStepper } from '@/components/voice/VoiceProgressStepper';
import { EntityPanel } from '@/entity/core/EntityPanel';
import { cn } from '@/lib/cn';
import { useDateTime, usePlainDate } from '@/lib/format';
import type { VoiceCaptureMode } from '@/lib/voice-drafts';
import {
    commitVoiceProposals,
    dismissVoiceProposal,
    redraftVoiceCapture,
    retryVoiceCapture,
    VoiceApiError,
    type VoiceCaptureView,
} from '@/lib/voice-upload-client';

import { formatVoiceClock, isVoiceProcessing, voiceCaptureHeading, VoiceStatusBadge } from './VoiceRow';

const MODES: VoiceCaptureMode[] = ['auto', 'task', 'note', 'meeting', 'transcript'];

function defaultSelectionFor(proposals: ProposalCard[]): Set<string> {
    return new Set(
        proposals.filter((item) => item.status === 'pending' && item.default_selected).map((item) => item.id),
    );
}

type Props = {
    capture: VoiceCaptureView;
    people: AssigneeOption[];
    committees?: CommitteeOption[];
    kpis?: KpiOption[];
    commentTargets?: CommentTargetOption[];
    tags?: string[];
    today: string;
    onClose: () => void;
    onDelete: (id: string) => void;
};

export function VoiceDetail({
    capture,
    people,
    committees = [],
    kpis = [],
    commentTargets = [],
    tags = [],
    today,
    onClose,
    onDelete,
}: Props) {
    const t = useTranslations('voice');
    const notesT = useTranslations('notes');
    const common = useTranslations('common');
    const notice = useNotice();
    const moment = useDateTime();
    const plainDate = usePlainDate();

    const [selectedIds, setSelectedIds] = useState<Set<string> | null>(null);
    const [payloadEdits, setPayloadEdits] = useState<Record<string, Record<string, unknown>>>({});
    const [committing, setCommitting] = useState(false);
    const [redrafting, setRedrafting] = useState(false);
    const [retrying, setRetrying] = useState(false);
    const [editingTranscript, setEditingTranscript] = useState(false);
    const [transcriptDraft, setTranscriptDraft] = useState(capture.transcript ?? '');
    const [modeDraft, setModeDraft] = useState<VoiceCaptureMode>(capture.mode);
    const [panelError, setPanelError] = useState<string | null>(null);
    const [orphanPrompt, setOrphanPrompt] = useState<{ parentId: string | null; runId: string } | null>(null);
    const [destinationConfirmAction, setDestinationConfirmAction] = useState<'retry' | 'redraft' | null>(null);
    const [playbackSecond, setPlaybackSecond] = useState<number | null>(null);
    const [copied, setCopied] = useState(false);

    const audioRef = useRef<HTMLAudioElement | null>(null);

    useEffect(() => {
        setTranscriptDraft(capture.transcript ?? '');
        setModeDraft(capture.mode);
    }, [capture.id, capture.transcript, capture.mode]);

    const proposals = useMemo<ProposalCard[]>(() => {
        return (capture.proposals ?? []).map((proposal) => {
            const edited = payloadEdits[proposal.id];
            return edited ? { ...proposal, payload: edited } : proposal;
        });
    }, [capture.proposals, payloadEdits]);

    const selectedProposalIds = useMemo<ReadonlySet<string>>(() => {
        if (!selectedIds) {
            return defaultSelectionFor(proposals);
        }
        const pendingIds = new Set(proposals.filter((item) => item.status === 'pending').map((item) => item.id));
        return new Set([...selectedIds].filter((id) => pendingIds.has(id)));
    }, [proposals, selectedIds]);

    const modeOptions = useMemo(
        () => MODES.map((candidate) => ({ value: candidate, label: t(`modes.${candidate}`) })),
        [t],
    );

    const resolveError = useCallback(
        (code: string | null): string | null => {
            if (!code) {
                return null;
            }
            const known = [
                'not_configured',
                'missing_api_key',
                'credentials',
                'actor_not_allowed',
                'speech_not_configured',
                'budget_exceeded',
                'uncertain_run_pending',
                'ai_disabled',
                'destination_changed',
                'transcription_failed',
                'audio_expired',
                'transcript_expired',
                'busy',
                'empty_transcript',
            ] as const;
            if ((known as readonly string[]).includes(code)) {
                return t(`errors.${code}` as never);
            }
            if (code === 'stale' || code === 'expired' || code === 'cross_run') {
                return t('errors.stale_proposal');
            }
            if (code === 'duplicate') {
                return notesT('aiWarning_duplicate_kpi_reading');
            }
            if (
                code === 'required' ||
                code === 'invalid' ||
                code === 'max_length' ||
                code === 'rule_violation' ||
                code === 'parent_unselected' ||
                code === 'parent_required'
            ) {
                return t('errors.invalid_proposal');
            }
            return common('error');
        },
        [t, notesT, common],
    );

    const handleToggleProposal = (proposalId: string) => {
        setOrphanPrompt(null);
        setSelectedIds((prev) => {
            const current = new Set(prev ?? defaultSelectionFor(proposals));
            if (current.has(proposalId)) {
                current.delete(proposalId);
            } else {
                current.add(proposalId);
            }
            return current;
        });
    };

    const handleSelectAllProposals = (ids: string[]) => {
        setOrphanPrompt(null);
        setSelectedIds(new Set(ids));
    };

    const handleUpdatePayload = (proposalId: string, nextPayload: Record<string, unknown>) => {
        setPayloadEdits((prev) => ({ ...prev, [proposalId]: nextPayload }));
    };

    const handleSeekAudio = (seconds: number) => {
        const audio = audioRef.current;
        if (!audio) {
            return;
        }
        audio.currentTime = Math.max(0, seconds);
        setPlaybackSecond(seconds);
        void audio.play().catch(() => undefined);
    };

    const handleOpenEntity = (entityType: string, entityId: string, proposal?: ProposalCard) => {
        if (entityType === 'note') {
            router.visit(`/notes?panel=${entityId}`);
        } else if (entityType === 'task') {
            router.visit(`/tasks?view=all&panel=${entityId}`);
        } else if (entityType === 'kpi') {
            router.visit(`/kpis?panel=${entityId}`);
        } else if (entityType === 'person') {
            router.visit(`/people?panel=${entityId}`);
        } else if (entityType === 'committee') {
            router.visit(`/committees?panel=${entityId}`);
        } else if (entityType === 'committee_decision') {
            const committeeId = typeof proposal?.payload.committee_id === 'string' ? proposal.payload.committee_id : '';
            router.visit(committeeId ? `/committees?panel=${committeeId}` : '/committees');
        }
    };

    const handleDismissProposal = async (proposalId: string) => {
        setPanelError(null);
        try {
            await dismissVoiceProposal(proposalId);
            setSelectedIds((prev) => {
                const current = new Set(prev ?? defaultSelectionFor(proposals));
                current.delete(proposalId);
                return current;
            });
            router.reload({ only: ['captures', 'nav'], async: true });
        } catch (error) {
            const code = error instanceof VoiceApiError ? error.code : 'invalid';
            setPanelError(resolveError(code));
        }
    };

    const executeCommit = async (unlinkOrphanedChildren: boolean, extraIncludeIds: string[] = []) => {
        const pending = proposals.filter((item) => item.status === 'pending');
        const chosenSet = new Set([...selectedProposalIds, ...extraIncludeIds]);
        const chosen = pending.filter((item) => chosenSet.has(item.id));
        if (chosen.length === 0) {
            return;
        }

        const runId = chosen[0].run_id;

        if (!unlinkOrphanedChildren) {
            for (const item of chosen) {
                if (!item.depends_on_id) {
                    continue;
                }
                const parent = proposals.find((candidate) => candidate.id === item.depends_on_id);
                if (!parent) {
                    setOrphanPrompt({ parentId: null, runId });
                    return;
                }
                if (parent.status !== 'approved' && !chosenSet.has(parent.id)) {
                    setOrphanPrompt({ parentId: parent.id, runId });
                    return;
                }
            }
        }

        setCommitting(true);
        setPanelError(null);
        setOrphanPrompt(null);

        try {
            const outcome = await commitVoiceProposals(
                runId,
                chosen.map((item) => ({
                    id: item.id,
                    payload: payloadEdits[item.id] ?? item.payload,
                })),
                unlinkOrphanedChildren,
            );
            setSelectedIds(null);
            notice(t('inbox.createdNotice', { count: outcome.committed.length }));
            router.reload({ only: ['captures', 'nav'], async: true });
        } catch (error) {
            const code = error instanceof VoiceApiError ? error.code : 'invalid';
            setPanelError(resolveError(code));
        } finally {
            setCommitting(false);
        }
    };

    const handleRedraft = async (
        options: {
            useEditedTranscript?: boolean;
            confirmDestination?: boolean;
        } = {},
    ) => {
        setRedrafting(true);
        setPanelError(null);
        setDestinationConfirmAction(null);
        try {
            const updated = await redraftVoiceCapture(capture.id, {
                transcript: options.useEditedTranscript ? transcriptDraft : undefined,
                mode: options.useEditedTranscript ? modeDraft : capture.mode,
                confirmDestinationChange: options.confirmDestination ?? false,
            });
            setEditingTranscript(false);
            setSelectedIds(null);
            notice(updated.mode === 'transcript' ? common('saved') : t('inbox.redraftQueued'));
            router.reload({ only: ['captures', 'nav'], async: true });
        } catch (error) {
            const code = error instanceof VoiceApiError ? error.code : 'invalid';
            if (code === 'destination_changed') {
                setDestinationConfirmAction('redraft');
            } else {
                setPanelError(resolveError(code));
            }
        } finally {
            setRedrafting(false);
        }
    };

    const handleRetryTranscription = async (confirmDestination = false) => {
        setRetrying(true);
        setPanelError(null);
        setDestinationConfirmAction(null);
        try {
            await retryVoiceCapture(capture.id, confirmDestination);
            notice(t('inbox.retryQueued'));
            router.reload({ only: ['captures', 'nav'], async: true });
        } catch (error) {
            const code = error instanceof VoiceApiError ? error.code : 'transcription_failed';
            if (code === 'destination_changed') {
                setDestinationConfirmAction('retry');
            } else {
                setPanelError(resolveError(code));
            }
        } finally {
            setRetrying(false);
        }
    };

    const handleDelete = () => {
        onDelete(capture.id);
    };

    const handleCopyTranscript = async () => {
        if (!capture.transcript || typeof navigator === 'undefined' || !navigator.clipboard) {
            return;
        }
        await navigator.clipboard.writeText(capture.transcript);
        setCopied(true);
        notice(t('copied'));
        window.setTimeout(() => setCopied(false), 1800);
    };

    const processing = isVoiceProcessing(capture.status);
    const hasTranscript = Boolean(capture.transcript && capture.transcript.trim().length > 0);
    const canRedraft = hasTranscript && !processing && capture.status !== 'completed' && capture.status !== 'expired';
    const pendingProposals = useMemo(() => proposals.filter((item) => item.status === 'pending'), [proposals]);
    const approvedProposals = useMemo(() => proposals.filter((item) => item.status === 'approved'), [proposals]);
    const heading = voiceCaptureHeading(capture, t(`modes.${capture.mode}`));

    return (
        <EntityPanel
            name={heading}
            close={onClose}
            menu={
                <>
                    {canRedraft && (
                        <MenuItem
                            onClick={() => {
                                setTranscriptDraft(capture.transcript ?? '');
                                setModeDraft(capture.mode);
                                setEditingTranscript(true);
                            }}
                        >
                            <Pencil aria-hidden={true} />
                            {t('inbox.editAndRedraft')}
                        </MenuItem>
                    )}
                    <MenuItem tone="danger" onClick={handleDelete}>
                        <Trash2 aria-hidden={true} />
                        {t('inbox.deleteRecording')}
                    </MenuItem>
                </>
            }
            actions={
                hasTranscript ? (
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon-sm"
                        className="rounded-full"
                        aria-label={copied ? t('copied') : t('copyTranscript')}
                        title={copied ? t('copied') : t('copyTranscript')}
                        onClick={() => void handleCopyTranscript()}
                    >
                        {copied ? <Check className="size-4 text-accent" /> : <Copy className="size-4" />}
                    </Button>
                ) : undefined
            }
            footer={
                <div className="flex items-center justify-end">
                    <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        className="text-danger hover:bg-danger/10 hover:text-danger"
                        onClick={handleDelete}
                    >
                        <Trash2 className="size-4" aria-hidden />
                        {t('inbox.deleteRecording')}
                    </Button>
                </div>
            }
        >
            <div className="grid gap-6">
                <h2
                    dir="auto"
                    tabIndex={-1}
                    className="line-clamp-2 text-xl leading-snug font-semibold text-text outline-none sm:text-2xl"
                >
                    {heading}
                </h2>

                <PropertySheet>
                    <Property icon={Mic} label={t('inbox.statusLabel')}>
                        <div className="flex flex-wrap items-center gap-2">
                            <VoiceStatusBadge
                                status={capture.status}
                                label={t(`inbox.status.${capture.status}` as never)}
                            />
                        </div>
                    </Property>
                    <Property icon={Tag} label={t('modeLabel')}>
                        <span className="text-sm text-text">{t(`modes.${capture.mode}`)}</span>
                    </Property>
                    {capture.target_type && capture.target_id && capture.target_label && (
                        <Property icon={Link2} label={t('inbox.targetLabel')}>
                            <button
                                type="button"
                                onClick={() => handleOpenEntity(capture.target_type!, capture.target_id!)}
                                className="inline-flex items-center gap-1.5 text-sm font-medium text-accent hover:underline"
                            >
                                <bdi className="truncate">{capture.target_label}</bdi>
                                <ArrowUpRight className="size-3.5 shrink-0" aria-hidden />
                            </button>
                        </Property>
                    )}
                    <Property icon={CalendarDays} label={t('inbox.recordedLabel')}>
                        <div className="flex flex-wrap items-center gap-2 text-sm text-text">
                            <time dateTime={capture.captured_at}>{moment(capture.captured_at)}</time>
                            {capture.captured_at_uncertain && (
                                <span className="inline-flex items-center gap-1 rounded-full bg-warning/12 px-2 py-0.5 text-xs text-warning">
                                    <AlertTriangle className="size-3" aria-hidden />
                                    {t('inbox.uncertainDate')}
                                </span>
                            )}
                        </div>
                    </Property>
                    {capture.duration_seconds > 0 && (
                        <Property icon={Clock} label={t('inbox.durationLabel')}>
                            <span className="text-sm text-text tabular-nums">
                                {formatVoiceClock(capture.duration_seconds)}
                            </span>
                        </Property>
                    )}
                    {capture.transcript_expires_at && capture.status !== 'expired' && (
                        <Property icon={Clock} label={t('inbox.expiresLabel')}>
                            <span className="text-sm text-text-muted">{moment(capture.transcript_expires_at)}</span>
                        </Property>
                    )}
                </PropertySheet>

                {/* Private audio section */}
                {capture.has_audio && (
                    <RecordSection title={t('inbox.audioHeading')}>
                        <audio
                            ref={audioRef}
                            controls
                            preload="none"
                            src={`/voice/captures/${capture.id}/audio`}
                            onTimeUpdate={(event) => setPlaybackSecond(event.currentTarget.currentTime)}
                            className="w-full"
                        />
                    </RecordSection>
                )}

                {/* Live processing status */}
                {processing && (
                    <div className="rounded-2xl border border-border/70 bg-bg/45 px-5 py-5">
                        <VoiceProgressStepper
                            stage={
                                capture.status === 'transcribed' || capture.status === 'planning'
                                    ? 'planning'
                                    : 'transcribing'
                            }
                            includePlanning={capture.mode !== 'transcript'}
                            subtitle={
                                capture.status === 'transcribed' || capture.status === 'planning'
                                    ? t('planning')
                                    : t('transcribing')
                            }
                            labels={{
                                upload: t('steps.upload'),
                                transcribe: t('steps.transcribe'),
                                draft: t('steps.draft'),
                                ready: t('steps.ready'),
                            }}
                        />
                    </div>
                )}

                {/* Failed / cancelled banner with targeted retry */}
                {(capture.status === 'failed' || capture.status === 'cancelled') && (
                    <div role="alert" className="grid gap-3 rounded-2xl border border-danger/30 bg-danger/8 p-4">
                        <div className="flex items-start gap-2.5 text-sm text-danger">
                            <AlertCircle className="mt-0.5 size-4 shrink-0" aria-hidden />
                            <p>{resolveError(capture.error_code) ?? t('errors.transcription_failed')}</p>
                        </div>

                        {destinationConfirmAction && (
                            <div className="grid gap-2 rounded-xl bg-surface p-3 text-xs text-text-muted ring-1 ring-border/70">
                                <p>{t('destinationChangedConfirm')}</p>
                                <Button
                                    type="button"
                                    size="sm"
                                    disabled={retrying || redrafting}
                                    onClick={() =>
                                        destinationConfirmAction === 'retry'
                                            ? void handleRetryTranscription(true)
                                            : void handleRedraft({ confirmDestination: true })
                                    }
                                >
                                    {t('confirmAndRetry')}
                                </Button>
                            </div>
                        )}

                        {!destinationConfirmAction && (
                            <div className="flex flex-wrap items-center gap-2">
                                {hasTranscript ? (
                                    <Button
                                        type="button"
                                        size="sm"
                                        disabled={redrafting}
                                        onClick={() => void handleRedraft()}
                                    >
                                        <RotateCcw className="size-3.5" aria-hidden />
                                        {t('inbox.retryPlanning')}
                                    </Button>
                                ) : (
                                    capture.has_audio && (
                                        <Button
                                            type="button"
                                            size="sm"
                                            disabled={retrying}
                                            onClick={() => void handleRetryTranscription(false)}
                                        >
                                            <RotateCcw className="size-3.5" aria-hidden />
                                            {t('inbox.retryTranscription')}
                                        </Button>
                                    )
                                )}
                            </div>
                        )}
                    </div>
                )}

                {/* Destination change prompt triggered during manual re-draft */}
                {destinationConfirmAction === 'redraft' &&
                    capture.status !== 'failed' &&
                    capture.status !== 'cancelled' && (
                        <div
                            role="alert"
                            className="flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-warning/35 bg-warning/10 px-4 py-3 text-xs text-warning"
                        >
                            <span>{t('destinationChangedConfirm')}</span>
                            <Button
                                type="button"
                                size="sm"
                                disabled={redrafting}
                                onClick={() =>
                                    void handleRedraft({
                                        useEditedTranscript: editingTranscript,
                                        confirmDestination: true,
                                    })
                                }
                            >
                                {t('confirmAndRetry')}
                            </Button>
                        </div>
                    )}

                {/* Explicit orphan-child choice when parent note is unselected or dismissed (AI-B08) */}
                {orphanPrompt && (
                    <div
                        role="alert"
                        className="grid gap-2.5 rounded-2xl border border-warning/35 bg-warning/10 p-4 text-xs text-text"
                    >
                        <p className="flex items-start gap-2 text-warning">
                            <AlertTriangle className="mt-0.5 size-4 shrink-0" aria-hidden />
                            <span>
                                {orphanPrompt.parentId
                                    ? t('inbox.orphanChildPrompt')
                                    : t('inbox.orphanDismissedPrompt')}
                            </span>
                        </p>
                        <div className="flex flex-wrap items-center gap-2">
                            {orphanPrompt.parentId && (
                                <Button
                                    type="button"
                                    size="sm"
                                    disabled={committing}
                                    onClick={() => void executeCommit(false, [orphanPrompt.parentId!])}
                                >
                                    {t('inbox.includeParentNote')}
                                </Button>
                            )}
                            <Button
                                type="button"
                                variant={orphanPrompt.parentId ? 'outline' : 'primary'}
                                size="sm"
                                disabled={committing}
                                onClick={() => void executeCommit(true)}
                            >
                                {t('inbox.createUnlinked')}
                            </Button>
                            <Button type="button" variant="ghost" size="sm" onClick={() => setOrphanPrompt(null)}>
                                {common('cancel')}
                            </Button>
                        </div>
                    </div>
                )}

                {/* Created items: slick, minimal clickable rows showing exactly what was created */}
                {approvedProposals.length > 0 && (
                    <RecordSection title={t('inbox.createdHeading')}>
                        <ul className="grid gap-2">
                            {approvedProposals.map((item) => {
                                const kindKey =
                                    item.kind === 'create_note'
                                        ? 'aiKindNote'
                                        : item.kind === 'create_committee_decision'
                                          ? 'aiKindDecision'
                                          : item.kind === 'create_kpi_reading'
                                            ? 'aiKindKpiReading'
                                            : item.kind === 'create_comment'
                                              ? 'aiKindComment'
                                              : 'aiKindTask';
                                const title =
                                    (typeof item.payload.title === 'string' && item.payload.title.trim()) ||
                                    (item.kind === 'create_kpi_reading' &&
                                        typeof item.payload.kpi_name === 'string' &&
                                        [
                                            item.payload.kpi_name.trim(),
                                            typeof item.payload.value === 'string' ? item.payload.value.trim() : '',
                                        ]
                                            .filter(Boolean)
                                            .join(' · ')) ||
                                    (item.kind === 'create_comment' &&
                                        typeof item.payload.entity_label === 'string' &&
                                        item.payload.entity_label.trim()) ||
                                    notesT(kindKey);
                                const rawDate =
                                    (typeof item.payload.note_date === 'string' && item.payload.note_date) ||
                                    (typeof item.payload.due_date === 'string' && item.payload.due_date) ||
                                    (typeof item.payload.decision_date === 'string' && item.payload.decision_date) ||
                                    (typeof item.payload.reading_date === 'string' && item.payload.reading_date) ||
                                    null;
                                const Icon =
                                    item.kind === 'create_note'
                                        ? NotebookPen
                                        : item.kind === 'create_committee_decision'
                                          ? Landmark
                                          : item.kind === 'create_kpi_reading'
                                            ? Target
                                            : item.kind === 'create_comment'
                                              ? MessageSquare
                                              : CheckSquare;
                                const canOpen = Boolean(item.result_entity_type && item.result_entity_id);

                                return (
                                    <li key={item.id}>
                                        <button
                                            type="button"
                                            disabled={!canOpen}
                                            onClick={() =>
                                                canOpen &&
                                                handleOpenEntity(item.result_entity_type!, item.result_entity_id!, item)
                                            }
                                            className="group flex w-full items-center gap-3 rounded-2xl border border-border/60 bg-bg/45 px-3.5 py-3 text-start transition-colors hover:border-accent/40 hover:bg-surface-raised/60 disabled:cursor-default disabled:hover:border-border/60 disabled:hover:bg-bg/45"
                                        >
                                            <span className="grid size-8 shrink-0 place-items-center rounded-xl bg-success/12 text-success">
                                                <Icon className="size-4" aria-hidden />
                                            </span>
                                            <span className="grid min-w-0 flex-1 gap-0.5">
                                                <span
                                                    dir="auto"
                                                    className="truncate text-sm font-medium text-text group-hover:text-accent"
                                                >
                                                    {title}
                                                </span>
                                                <span className="flex flex-wrap items-center gap-1.5 text-xs text-text-muted">
                                                    <span>{notesT(kindKey)}</span>
                                                    {rawDate && (
                                                        <>
                                                            <span aria-hidden className="opacity-50">
                                                                ·
                                                            </span>
                                                            <span className="tabular-nums">{plainDate(rawDate)}</span>
                                                        </>
                                                    )}
                                                </span>
                                            </span>
                                            {canOpen && (
                                                <ArrowUpRight
                                                    className="size-4 shrink-0 text-text-muted transition-colors group-hover:text-accent"
                                                    aria-hidden
                                                />
                                            )}
                                        </button>
                                    </li>
                                );
                            })}
                        </ul>
                    </RecordSection>
                )}

                {/* Quiet empty review receipt when all suggestions were dismissed without creating items */}
                {!processing &&
                    capture.status === 'completed' &&
                    approvedProposals.length === 0 &&
                    pendingProposals.length === 0 &&
                    hasTranscript && (
                        <p className="rounded-2xl border border-border/60 bg-bg/40 px-4 py-3 text-xs text-text-muted">
                            {t('inbox.dismissedAllNotice')}
                        </p>
                    )}

                {/* Calm card when AI found no notes or tasks — Re-draft here, Delete in bottom bar */}
                {!processing &&
                    capture.status === 'ready' &&
                    pendingProposals.length === 0 &&
                    approvedProposals.length === 0 &&
                    hasTranscript &&
                    capture.mode !== 'transcript' && (
                        <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-border/70 bg-bg/45 px-4 py-3.5">
                            <p className="text-xs text-text-muted">{t('inbox.noSuggestionsFound')}</p>
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                disabled={redrafting}
                                onClick={() => void handleRedraft()}
                            >
                                <RotateCcw className="size-3.5" aria-hidden />
                                {t('inbox.redraftButton')}
                            </Button>
                        </div>
                    )}

                {/* Pending proposals review workspace (only shown while items actually await review) */}
                {!processing &&
                    capture.status !== 'expired' &&
                    capture.status !== 'completed' &&
                    pendingProposals.length > 0 && (
                        <div className={cn(approvedProposals.length > 0 && 'border-t border-border/60 pt-5')}>
                            <ProposalReviewPanel
                                title={t('inbox.proposalsTitle')}
                                today={today}
                                proposals={pendingProposals}
                                selectedIds={selectedProposalIds}
                                people={people}
                                committees={committees}
                                kpis={kpis}
                                commentTargets={commentTargets}
                                availableTags={tags}
                                loading={redrafting}
                                committing={committing}
                                stale={false}
                                error={panelError}
                                hideClose={true}
                                showSaveForLaterButton={pendingProposals.length > 0}
                                onToggleSelect={handleToggleProposal}
                                onSelectAll={handleSelectAllProposals}
                                onUpdatePayload={handleUpdatePayload}
                                onDismiss={(id) => void handleDismissProposal(id)}
                                onCommit={() => void executeCommit(false)}
                                onRedraft={() => void handleRedraft()}
                                onSaveForLater={() => notice(t('inbox.savedForLater'))}
                                onSeekAudio={capture.has_audio ? handleSeekAudio : undefined}
                                onOpenEntity={handleOpenEntity}
                            />
                        </div>
                    )}

                {/* Private transcript & inline Edit + Re-draft */}
                {capture.status === 'expired' ? (
                    <RecordSection title={t('inbox.transcriptHeading')} ruled={true}>
                        <p className="rounded-2xl border border-border/60 bg-bg/50 px-4 py-6 text-center text-sm text-text-muted">
                            {t('inbox.expiredNotice')}
                        </p>
                    </RecordSection>
                ) : (
                    hasTranscript && (
                        <RecordSection
                            title={t('inbox.transcriptHeading')}
                            ruled={true}
                            aside={
                                canRedraft ? (
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        className="ms-auto h-7 px-2 text-xs"
                                        onClick={() => {
                                            setTranscriptDraft(capture.transcript ?? '');
                                            setModeDraft(capture.mode);
                                            setEditingTranscript((current) => !current);
                                        }}
                                    >
                                        <Pencil className="size-3.5" aria-hidden />
                                        {editingTranscript ? common('cancel') : t('inbox.editAndRedraft')}
                                    </Button>
                                ) : undefined
                            }
                        >
                            {editingTranscript ? (
                                <div className="grid gap-3 rounded-2xl border border-border/70 bg-bg/40 p-4">
                                    <Textarea
                                        dir="auto"
                                        rows={6}
                                        aria-label={t('inbox.transcriptHeading')}
                                        value={transcriptDraft}
                                        disabled={redrafting}
                                        onChange={(event) => setTranscriptDraft(event.target.value)}
                                    />
                                    <div className="flex flex-wrap items-center justify-between gap-3">
                                        <Segmented
                                            label={t('modeLabel')}
                                            value={modeDraft}
                                            options={modeOptions}
                                            onChange={setModeDraft}
                                        />
                                        <Button
                                            type="button"
                                            size="sm"
                                            disabled={redrafting || !transcriptDraft.trim()}
                                            onClick={() => void handleRedraft({ useEditedTranscript: true })}
                                        >
                                            <Sparkles className="size-3.5" aria-hidden />
                                            {t('inbox.saveAndRedraft')}
                                        </Button>
                                    </div>
                                </div>
                            ) : capture.segments.length > 0 ? (
                                <div
                                    dir="auto"
                                    className="grid gap-2 rounded-2xl border border-border/60 bg-bg/40 p-3.5 text-sm leading-relaxed"
                                >
                                    {capture.segments.map((segment, index) => {
                                        const playingHere =
                                            playbackSecond !== null &&
                                            playbackSecond >= segment.start_seconds &&
                                            playbackSecond <= segment.end_seconds;
                                        return (
                                            <div
                                                key={`${segment.start_seconds}-${index}`}
                                                className={cn(
                                                    'grid gap-0.5 rounded-xl px-2.5 py-1.5 transition-colors',
                                                    playingHere && 'bg-accent/10 ring-1 ring-accent/25',
                                                )}
                                            >
                                                <div className="flex items-center gap-2 text-xs text-text-muted">
                                                    {segment.speaker && (
                                                        <span className="font-medium text-accent">
                                                            {segment.speaker}
                                                        </span>
                                                    )}
                                                    {capture.has_audio ? (
                                                        <button
                                                            type="button"
                                                            onClick={() => handleSeekAudio(segment.start_seconds)}
                                                            title={t('jumpToTimestamp')}
                                                            className="rounded px-1 py-0.5 tabular-nums transition-colors hover:bg-muted hover:text-text"
                                                        >
                                                            {formatVoiceClock(segment.start_seconds)}
                                                        </button>
                                                    ) : (
                                                        <span className="tabular-nums">
                                                            {formatVoiceClock(segment.start_seconds)}
                                                        </span>
                                                    )}
                                                </div>
                                                <p className="whitespace-pre-wrap text-text">{segment.text}</p>
                                            </div>
                                        );
                                    })}
                                </div>
                            ) : (
                                <p
                                    dir="auto"
                                    className="rounded-2xl border border-border/60 bg-bg/40 p-4 whitespace-pre-wrap text-sm leading-relaxed text-text"
                                >
                                    {capture.transcript}
                                </p>
                            )}
                        </RecordSection>
                    )
                )}
            </div>
        </EntityPanel>
    );
}
