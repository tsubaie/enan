import {
    AlertTriangle,
    ArrowUpRight,
    CalendarDays,
    Check,
    CheckSquare,
    Flag,
    Landmark,
    Link2,
    MessageSquare,
    NotebookPen,
    Pencil,
    Play,
    RotateCcw,
    Sparkles,
    Tag,
    Target,
    User,
    X,
} from 'lucide-react';
import { useId, useState } from 'react';
import { useTranslations } from 'use-intl';

import { cn } from '@/lib/cn';
import { usePlainDate } from '@/lib/format';

import { Button } from '../Button';
import { Checkbox } from '../Checkbox';
import { DatePicker } from '../DatePicker';
import { Input } from '../Input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '../Select';
import { TagField } from '../TagField';
import { Textarea } from '../Textarea';

export type ProposalKind =
    | 'create_task'
    | 'create_committee_decision'
    | 'note_tags'
    | 'create_note'
    | 'create_kpi_reading'
    | 'create_comment';
export type ProposalStatus = 'pending' | 'approved' | 'dismissed' | 'superseded' | 'expired';

export type ProposalWarningMatch = {
    entity_type: string;
    id: string;
    title: string;
    committee_id?: string | null;
};

export type ProposalWarning = {
    code: string;
    candidates?: string[];
    matches?: ProposalWarningMatch[];
};

export type TaskProposalPayload = {
    title: string;
    description?: string | null;
    owner_id?: string | null;
    owner_name?: string | null;
    due_date?: string | null;
    priority?: 'low' | 'medium' | 'high' | 'urgent' | null;
    source_note_id?: string | null;
    committee_id?: string | null;
    committee_name?: string | null;
    evidence_timestamp_seconds?: number | null;
};

export type CreateNoteProposalPayload = {
    title: string;
    content?: string | null;
    note_date?: string | null;
    committee_id?: string | null;
    committee_name?: string | null;
    tags?: string[];
    evidence_timestamp_seconds?: number | null;
};

export type DecisionProposalPayload = {
    committee_id: string;
    committee_name?: string | null;
    title: string;
    rationale?: string | null;
    decision_date?: string | null;
    source_note_id?: string | null;
    evidence_timestamp_seconds?: number | null;
};

export type KpiReadingProposalPayload = {
    kpi_id?: string | null;
    kpi_name?: string | null;
    kpi_unit?: 'count' | 'percent' | 'sar' | 'usd' | 'points' | null;
    reading_date?: string | null;
    value: string;
    note?: string | null;
    overwrite?: boolean;
    evidence_timestamp_seconds?: number | null;
};

export type CommentProposalPayload = {
    entity_type: 'task' | 'person' | 'kpi';
    entity_id?: string | null;
    entity_label?: string | null;
    body: string;
    evidence_timestamp_seconds?: number | null;
};

export type TagSuggestion = {
    name: string;
    is_existing: boolean;
    selected: boolean;
};

export type NoteTagsProposalPayload = {
    note_id: string;
    tags: TagSuggestion[];
    remaining_slots: number;
    current_tag_count: number;
};

export type ProposalCard = {
    id: string;
    run_id: string;
    generation: number;
    kind: ProposalKind;
    status: ProposalStatus;
    position: number;
    depends_on_id: string | null;
    payload: Record<string, unknown>;
    source_quote: string | null;
    warnings: ProposalWarning[];
    default_selected: boolean;
    result_entity_type: string | null;
    result_entity_id: string | null;
};

export type ProposalBatch = {
    run_id: string;
    generation: number;
    source_revision: number | null;
    proposals: ProposalCard[];
};

export type AssigneeOption = {
    id: string;
    full_name: string;
};

export type CommitteeOption = {
    id: string;
    name: string;
};

export type KpiOption = {
    id: string;
    name: string;
    unit: 'count' | 'percent' | 'sar' | 'usd' | 'points';
};

export type CommentTargetOption = {
    entity_type: 'task' | 'person' | 'kpi';
    id: string;
    label: string;
};

type Props = {
    title: string;
    today: string;
    proposals: ProposalCard[];
    selectedIds: ReadonlySet<string>;
    people: AssigneeOption[];
    committees?: CommitteeOption[];
    kpis?: KpiOption[];
    commentTargets?: CommentTargetOption[];
    availableTags?: string[];
    loading: boolean;
    committing: boolean;
    stale: boolean;
    error: string | null;
    onToggleSelect: (id: string) => void;
    onSelectAll?: (ids: string[]) => void;
    onUpdatePayload: (id: string, payload: Record<string, unknown>) => void;
    onDismiss: (id: string) => void;
    onCommit: () => void;
    onRedraft: () => void;
    onSaveForLater: () => void;
    onSeekAudio?: (seconds: number) => void;
    onOpenEntity?: (entityType: string, entityId: string) => void;
    hideClose?: boolean;
    showSaveForLaterButton?: boolean;
};

const PRIORITIES = ['low', 'medium', 'high', 'urgent'] as const;

function formatTimestamp(seconds: number): string {
    const safe = Math.max(0, Math.floor(seconds));
    const mins = Math.floor(safe / 60);
    const secs = safe % 60;
    return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`;
}

function formatReadingValue(value: string, unit: KpiReadingProposalPayload['kpi_unit']): string {
    const trimmed = value.trim();
    if (!trimmed) {
        return '';
    }
    switch (unit) {
        case 'percent':
            return `${trimmed}%`;
        case 'sar':
            return `${trimmed} SAR`;
        case 'usd':
            return `$${trimmed}`;
        case 'points':
            return `${trimmed} pts`;
        default:
            return trimmed;
    }
}

// Pure reusable Proposal Review UI (AI-B07, AI-B08, AI-B09, ADR 0085).
// Shows calm, scan-first proposal rows in reading mode; editing fields opens only on demand.
export function ProposalReviewPanel({
    title,
    today,
    proposals,
    selectedIds,
    people,
    committees = [],
    kpis = [],
    commentTargets = [],
    availableTags = [],
    loading,
    committing,
    stale,
    error,
    onToggleSelect,
    onSelectAll,
    onUpdatePayload,
    onDismiss,
    onCommit,
    onRedraft,
    onSaveForLater,
    onSeekAudio,
    onOpenEntity,
    hideClose = false,
    showSaveForLaterButton = false,
}: Props) {
    const t = useTranslations('notes');
    const plainDate = usePlainDate();
    const [editingIds, setEditingIds] = useState<ReadonlySet<string>>(() => new Set());
    const [openQuotes, setOpenQuotes] = useState<ReadonlySet<string>>(() => new Set());
    const [confirmedDateIds, setConfirmedDateIds] = useState<ReadonlySet<string>>(() => new Set());

    const markDateConfirmed = (id: string) => {
        setConfirmedDateIds((prev) => {
            if (prev.has(id)) return prev;
            const next = new Set(prev);
            next.add(id);
            return next;
        });
    };

    const pendingProposals = proposals.filter((proposal) => proposal.status === 'pending');
    const selectedCount = pendingProposals.filter((proposal) => selectedIds.has(proposal.id)).length;
    const allPendingSelected = pendingProposals.length > 0 && selectedCount === pendingProposals.length;
    const canCommit = !loading && !committing && !stale && selectedCount > 0;

    const toggleEdit = (id: string) => {
        setEditingIds((current) => {
            const next = new Set(current);
            if (next.has(id)) {
                next.delete(id);
            } else {
                next.add(id);
            }
            return next;
        });
    };

    const openEdit = (id: string) => {
        setEditingIds((current) => (current.has(id) ? current : new Set(current).add(id)));
    };

    const toggleQuote = (id: string) => {
        setOpenQuotes((current) => {
            const next = new Set(current);
            if (next.has(id)) {
                next.delete(id);
            } else {
                next.add(id);
            }
            return next;
        });
    };

    const formatWarning = (warning: ProposalWarning) => {
        const key = `aiWarning_${warning.code}`;
        try {
            return t(key as never);
        } catch {
            return warning.code;
        }
    };

    return (
        <section aria-label={title} className="grid gap-3 rounded-2xl border border-accent/30 bg-surface-raised/60 p-4">
            <header className="flex items-center justify-between gap-2">
                <div className="flex min-w-0 flex-wrap items-center gap-2.5">
                    <span className="inline-flex items-center gap-1.5 text-sm font-semibold text-text">
                        <Sparkles className="size-4 shrink-0 text-accent" aria-hidden={true} />
                        {title}
                    </span>
                    {loading && (
                        <span role="status" className="text-xs text-accent">
                            {t('aiPlanning')}
                        </span>
                    )}
                    {!loading && pendingProposals.length > 1 && onSelectAll && (
                        <button
                            type="button"
                            disabled={committing}
                            onClick={() =>
                                onSelectAll(allPendingSelected ? [] : pendingProposals.map((item) => item.id))
                            }
                            className="text-xs font-medium text-accent transition-colors hover:text-accent/80 disabled:opacity-50"
                        >
                            {allPendingSelected ? t('aiUnselectAll') : t('aiSelectAll')}
                        </button>
                    )}
                </div>
                {!hideClose && (
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon-sm"
                        onClick={onSaveForLater}
                        aria-label={t('aiSaveForLater')}
                    >
                        <X className="size-4" aria-hidden={true} />
                    </Button>
                )}
            </header>

            {stale && (
                <div
                    role="alert"
                    className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-warning/35 bg-warning/10 px-3 py-2 text-xs text-warning"
                >
                    <span className="flex items-center gap-2">
                        <AlertTriangle className="size-4 shrink-0" aria-hidden={true} />
                        {t('aiProposalsStale')}
                    </span>
                    <Button type="button" variant="outline" size="sm" disabled={loading} onClick={onRedraft}>
                        <RotateCcw className="size-3.5" aria-hidden={true} />
                        {t('aiRedraft')}
                    </Button>
                </div>
            )}

            {error && (
                <div
                    role="alert"
                    className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-danger/35 bg-danger/10 px-3 py-2 text-xs text-danger"
                >
                    <span>{error}</span>
                    <Button type="button" variant="outline" size="sm" disabled={loading} onClick={onRedraft}>
                        {t('aiTryAgain')}
                    </Button>
                </div>
            )}

            {!loading && proposals.length === 0 && !error && (
                <p className="rounded-xl border border-border/60 bg-bg/50 px-3.5 py-3 text-sm text-text-muted">
                    {t('aiNoProposals')}
                </p>
            )}

            {proposals.length > 0 && (
                <div className="grid gap-2">
                    {proposals.map((proposal) => {
                        const isApproved = proposal.status === 'approved';
                        const isSelected = selectedIds.has(proposal.id);
                        const isEditing = !isApproved && editingIds.has(proposal.id);
                        const quoteOpen = openQuotes.has(proposal.id);
                        const editable =
                            proposal.kind === 'create_task' ||
                            proposal.kind === 'create_committee_decision' ||
                            proposal.kind === 'create_note' ||
                            proposal.kind === 'create_kpi_reading' ||
                            proposal.kind === 'create_comment';

                        const taskPayload =
                            proposal.kind === 'create_task'
                                ? (proposal.payload as unknown as TaskProposalPayload)
                                : null;
                        const notePayload =
                            proposal.kind === 'create_note'
                                ? (proposal.payload as unknown as CreateNoteProposalPayload)
                                : null;
                        const decisionPayload =
                            proposal.kind === 'create_committee_decision'
                                ? (proposal.payload as unknown as DecisionProposalPayload)
                                : null;
                        const tagsPayload =
                            proposal.kind === 'note_tags'
                                ? (proposal.payload as unknown as NoteTagsProposalPayload)
                                : null;
                        const kpiPayload =
                            proposal.kind === 'create_kpi_reading'
                                ? (proposal.payload as unknown as KpiReadingProposalPayload)
                                : null;
                        const commentPayload =
                            proposal.kind === 'create_comment'
                                ? (proposal.payload as unknown as CommentProposalPayload)
                                : null;

                        const parentProposal = proposal.depends_on_id
                            ? proposals.find((item) => item.id === proposal.depends_on_id)
                            : null;
                        const evidenceSeconds =
                            taskPayload?.evidence_timestamp_seconds ??
                            notePayload?.evidence_timestamp_seconds ??
                            decisionPayload?.evidence_timestamp_seconds ??
                            kpiPayload?.evidence_timestamp_seconds ??
                            commentPayload?.evidence_timestamp_seconds ??
                            null;

                        // Filter out warnings already resolved by user edits.
                        const activeWarnings = isApproved
                            ? []
                            : proposal.warnings.filter((warning) => {
                                  if (
                                      warning.code === 'unclear_date' &&
                                      (Boolean(taskPayload?.due_date) || confirmedDateIds.has(proposal.id))
                                  ) {
                                      return false;
                                  }
                                  if (
                                      (warning.code === 'ambiguous_owner' || warning.code === 'unknown_owner') &&
                                      taskPayload?.owner_id
                                  ) {
                                      return false;
                                  }
                                  if (
                                      (warning.code === 'ambiguous_committee' ||
                                          warning.code === 'unknown_committee') &&
                                      (taskPayload?.committee_id || notePayload?.committee_id)
                                  ) {
                                      return false;
                                  }
                                  if (
                                      (warning.code === 'ambiguous_kpi' || warning.code === 'unknown_kpi') &&
                                      kpiPayload?.kpi_id
                                  ) {
                                      return false;
                                  }
                                  if (warning.code === 'duplicate_kpi_reading' && kpiPayload?.overwrite) {
                                      return false;
                                  }
                                  if (
                                      (warning.code === 'ambiguous_comment_target' ||
                                          warning.code === 'unknown_comment_target') &&
                                      commentPayload?.entity_id
                                  ) {
                                      return false;
                                  }
                                  return true;
                              });

                        const resolvedOwnerName = taskPayload?.owner_id
                            ? (people.find((person) => person.id === taskPayload.owner_id)?.full_name ??
                              taskPayload.owner_name)
                            : null;

                        const committeeId = taskPayload?.committee_id ?? notePayload?.committee_id ?? null;
                        const resolvedCommitteeName = committeeId
                            ? (committees.find((committee) => committee.id === committeeId)?.name ??
                              taskPayload?.committee_name ??
                              notePayload?.committee_name ??
                              null)
                            : null;

                        const resolvedKpi = kpiPayload?.kpi_id
                            ? kpis.find((item) => item.id === kpiPayload.kpi_id)
                            : null;
                        const resolvedKpiName = resolvedKpi?.name ?? kpiPayload?.kpi_name ?? null;
                        const resolvedKpiUnit = resolvedKpi?.unit ?? kpiPayload?.kpi_unit ?? null;

                        const resolvedCommentTarget = commentPayload?.entity_id
                            ? commentTargets.find(
                                  (target) =>
                                      target.entity_type === commentPayload.entity_type &&
                                      target.id === commentPayload.entity_id,
                              )
                            : null;
                        const resolvedCommentLabel =
                            resolvedCommentTarget?.label ?? commentPayload?.entity_label ?? null;

                        const heading =
                            notePayload?.title ??
                            taskPayload?.title ??
                            decisionPayload?.title ??
                            (kpiPayload
                                ? [
                                      resolvedKpiName ?? t('aiKindKpiReading'),
                                      formatReadingValue(kpiPayload.value, resolvedKpiUnit),
                                  ]
                                      .filter(Boolean)
                                      .join(' · ')
                                : commentPayload
                                  ? (resolvedCommentLabel ?? t('aiKindComment'))
                                  : t('aiKindTags'));

                        return (
                            <article
                                key={proposal.id}
                                className={cn(
                                    'grid gap-2 rounded-xl border px-3.5 py-3 transition-colors',
                                    isApproved
                                        ? 'border-success/30 bg-success/5'
                                        : isSelected
                                          ? 'border-accent/45 bg-bg/85'
                                          : 'border-border/60 bg-bg/50',
                                )}
                            >
                                <div className="flex items-start gap-2.5">
                                    <div className="pt-0.5">
                                        {isApproved ? (
                                            <span
                                                aria-label={t('aiProposalApproved')}
                                                className="inline-flex size-5 items-center justify-center rounded-full bg-success/15 text-success"
                                            >
                                                <Check className="size-3.5" aria-hidden={true} />
                                            </span>
                                        ) : (
                                            <Checkbox
                                                aria-label={t('aiSelectProposal')}
                                                checked={isSelected}
                                                disabled={committing}
                                                onCheckedChange={() => onToggleSelect(proposal.id)}
                                            />
                                        )}
                                    </div>

                                    <div className="grid min-w-0 flex-1 gap-1.5">
                                        <div className="flex items-start justify-between gap-2">
                                            <div className="min-w-0">
                                                {isApproved ? (
                                                    <span className="flex flex-wrap items-center gap-2 text-sm font-medium text-text">
                                                        <span dir="auto">{heading}</span>
                                                        <span className="rounded-full bg-success/15 px-2 py-0.5 text-[11px] font-medium text-success">
                                                            {t('aiProposalApproved')}
                                                        </span>
                                                        {onOpenEntity &&
                                                            proposal.result_entity_type &&
                                                            proposal.result_entity_id && (
                                                                <button
                                                                    type="button"
                                                                    onClick={() =>
                                                                        proposal.result_entity_type ===
                                                                            'committee_decision' &&
                                                                        decisionPayload?.committee_id
                                                                            ? onOpenEntity(
                                                                                  'committee',
                                                                                  decisionPayload.committee_id,
                                                                              )
                                                                            : onOpenEntity(
                                                                                  proposal.result_entity_type!,
                                                                                  proposal.result_entity_id!,
                                                                              )
                                                                    }
                                                                    className="inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 text-xs font-medium text-accent transition-colors hover:bg-accent/10"
                                                                >
                                                                    <span>{t('aiOpenCreated')}</span>
                                                                    <ArrowUpRight
                                                                        className="size-3"
                                                                        aria-hidden={true}
                                                                    />
                                                                </button>
                                                            )}
                                                    </span>
                                                ) : (
                                                    <button
                                                        type="button"
                                                        dir="auto"
                                                        onClick={() => onToggleSelect(proposal.id)}
                                                        className="text-start text-sm font-medium text-text hover:text-accent"
                                                    >
                                                        {heading}
                                                    </button>
                                                )}
                                            </div>

                                            {!isApproved && (
                                                <div className="flex shrink-0 items-center gap-0.5">
                                                    {editable && (
                                                        <Button
                                                            type="button"
                                                            variant="ghost"
                                                            size="icon-sm"
                                                            disabled={committing}
                                                            aria-label={
                                                                isEditing ? t('aiDoneEditing') : t('aiEditProposal')
                                                            }
                                                            onClick={() => toggleEdit(proposal.id)}
                                                        >
                                                            {isEditing ? (
                                                                <Check
                                                                    className="size-3.5 text-accent"
                                                                    aria-hidden={true}
                                                                />
                                                            ) : (
                                                                <Pencil
                                                                    className="size-3.5 text-text-muted"
                                                                    aria-hidden={true}
                                                                />
                                                            )}
                                                        </Button>
                                                    )}
                                                    <Button
                                                        type="button"
                                                        variant="ghost"
                                                        size="icon-sm"
                                                        disabled={committing}
                                                        aria-label={t('aiDismissProposal')}
                                                        onClick={() => onDismiss(proposal.id)}
                                                    >
                                                        <X className="size-3.5 text-text-muted" aria-hidden={true} />
                                                    </Button>
                                                </div>
                                            )}
                                        </div>

                                        {/* Calm metadata summary in reading mode: show only set values + compact warnings. */}
                                        {!isEditing && (
                                            <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1 text-xs text-text-muted">
                                                <span className="inline-flex items-center gap-1">
                                                    {proposal.kind === 'create_note' && (
                                                        <>
                                                            <NotebookPen
                                                                className="size-3 text-accent"
                                                                aria-hidden={true}
                                                            />
                                                            {t('aiKindNote')}
                                                        </>
                                                    )}
                                                    {proposal.kind === 'create_task' && (
                                                        <>
                                                            <CheckSquare
                                                                className="size-3 text-accent"
                                                                aria-hidden={true}
                                                            />
                                                            {t('aiKindTask')}
                                                        </>
                                                    )}
                                                    {proposal.kind === 'create_committee_decision' && (
                                                        <>
                                                            <Landmark
                                                                className="size-3 text-accent"
                                                                aria-hidden={true}
                                                            />
                                                            {decisionPayload?.committee_name || t('aiKindDecision')}
                                                        </>
                                                    )}
                                                    {proposal.kind === 'note_tags' && (
                                                        <>
                                                            <Tag className="size-3 text-accent" aria-hidden={true} />
                                                            {t('aiKindTags')}
                                                        </>
                                                    )}
                                                    {proposal.kind === 'create_kpi_reading' && (
                                                        <>
                                                            <Target className="size-3 text-accent" aria-hidden={true} />
                                                            {t('aiKindKpiReading')}
                                                        </>
                                                    )}
                                                    {proposal.kind === 'create_comment' && (
                                                        <>
                                                            <MessageSquare
                                                                className="size-3 text-accent"
                                                                aria-hidden={true}
                                                            />
                                                            {t('aiKindComment')}
                                                        </>
                                                    )}
                                                </span>

                                                {parentProposal && (
                                                    <span className="inline-flex items-center gap-1 rounded-md bg-accent/10 px-1.5 py-0.5 text-accent">
                                                        <Link2 className="size-3" aria-hidden={true} />
                                                        {t('aiLinkedToNote')}
                                                    </span>
                                                )}

                                                {resolvedOwnerName && (
                                                    <span className="inline-flex items-center gap-1 text-text">
                                                        <User className="size-3 text-text-muted" aria-hidden={true} />
                                                        {resolvedOwnerName}
                                                    </span>
                                                )}

                                                {resolvedCommitteeName && (
                                                    <span className="inline-flex items-center gap-1 text-text">
                                                        <Landmark
                                                            className="size-3 text-text-muted"
                                                            aria-hidden={true}
                                                        />
                                                        {resolvedCommitteeName}
                                                    </span>
                                                )}

                                                {(taskPayload?.due_date ||
                                                    decisionPayload?.decision_date ||
                                                    notePayload?.note_date ||
                                                    kpiPayload?.reading_date) && (
                                                    <span className="inline-flex items-center gap-1 text-text">
                                                        <CalendarDays
                                                            className="size-3 text-text-muted"
                                                            aria-hidden={true}
                                                        />
                                                        {plainDate(
                                                            (taskPayload?.due_date ??
                                                                decisionPayload?.decision_date ??
                                                                notePayload?.note_date ??
                                                                kpiPayload?.reading_date)!,
                                                        )}
                                                    </span>
                                                )}

                                                {taskPayload?.priority && (
                                                    <span className="inline-flex items-center gap-1 text-text">
                                                        <Flag className="size-3 text-text-muted" aria-hidden={true} />
                                                        {t(`aiPriority_${taskPayload.priority}` as never)}
                                                    </span>
                                                )}

                                                {notePayload?.tags && notePayload.tags.length > 0 && (
                                                    <span className="inline-flex flex-wrap items-center gap-1">
                                                        {notePayload.tags.map((tag) => (
                                                            <span
                                                                key={tag}
                                                                className="rounded-full bg-surface-raised px-2 py-0.5 text-[11px] text-text-muted"
                                                            >
                                                                #{tag}
                                                            </span>
                                                        ))}
                                                    </span>
                                                )}

                                                {evidenceSeconds !== null && onSeekAudio && (
                                                    <button
                                                        type="button"
                                                        onClick={() => onSeekAudio(evidenceSeconds)}
                                                        className="inline-flex items-center gap-1 rounded-md bg-surface-raised px-1.5 py-0.5 tabular-nums text-text-muted transition-colors hover:bg-muted hover:text-text"
                                                    >
                                                        <Play className="size-2.5" aria-hidden={true} />
                                                        {formatTimestamp(evidenceSeconds)}
                                                    </button>
                                                )}

                                                {activeWarnings.map((warning, idx) => (
                                                    <button
                                                        key={`${warning.code}-${idx}`}
                                                        type="button"
                                                        disabled={!editable || committing}
                                                        onClick={() => editable && openEdit(proposal.id)}
                                                        className="inline-flex items-center gap-1 rounded-md bg-warning/10 px-1.5 py-0.5 text-warning transition-colors hover:bg-warning/20 disabled:cursor-default"
                                                    >
                                                        <AlertTriangle className="size-3 shrink-0" aria-hidden={true} />
                                                        {formatWarning(warning)}
                                                    </button>
                                                ))}

                                                {proposal.source_quote && (
                                                    <button
                                                        type="button"
                                                        onClick={() => toggleQuote(proposal.id)}
                                                        className="text-text-muted underline-offset-2 transition-colors hover:text-text hover:underline"
                                                    >
                                                        {t('aiShowSource')}
                                                    </button>
                                                )}
                                            </div>
                                        )}

                                        {/* Quick 1-click owner candidates directly in reading mode when ambiguous. */}
                                        {!isEditing &&
                                            taskPayload &&
                                            !taskPayload.owner_id &&
                                            activeWarnings.some(
                                                (w) =>
                                                    w.code === 'ambiguous_owner' &&
                                                    w.candidates &&
                                                    w.candidates.length > 0,
                                            ) && (
                                                <div className="flex flex-wrap gap-1.5 pt-0.5">
                                                    {activeWarnings
                                                        .filter((w) => w.code === 'ambiguous_owner')
                                                        .flatMap((w) => w.candidates ?? [])
                                                        .map((candidate) => (
                                                            <button
                                                                key={candidate}
                                                                type="button"
                                                                disabled={committing}
                                                                onClick={() => {
                                                                    const matched = people.find(
                                                                        (person) => person.full_name === candidate,
                                                                    );
                                                                    if (!matched) return;
                                                                    onUpdatePayload(proposal.id, {
                                                                        ...taskPayload,
                                                                        owner_id: matched.id,
                                                                        owner_name: matched.full_name,
                                                                    });
                                                                }}
                                                                className="rounded-md border border-warning/40 bg-warning/10 px-2 py-0.5 text-xs text-text transition-colors hover:bg-warning/20"
                                                            >
                                                                {candidate}
                                                            </button>
                                                        ))}
                                                </div>
                                            )}

                                        {/* Quick 1-click committee candidates directly in reading mode when ambiguous. */}
                                        {!isEditing &&
                                            (taskPayload || notePayload) &&
                                            !committeeId &&
                                            activeWarnings.some(
                                                (w) =>
                                                    w.code === 'ambiguous_committee' &&
                                                    w.candidates &&
                                                    w.candidates.length > 0,
                                            ) && (
                                                <div className="flex flex-wrap gap-1.5 pt-0.5">
                                                    {activeWarnings
                                                        .filter((w) => w.code === 'ambiguous_committee')
                                                        .flatMap((w) => w.candidates ?? [])
                                                        .map((candidate) => (
                                                            <button
                                                                key={candidate}
                                                                type="button"
                                                                disabled={committing}
                                                                onClick={() => {
                                                                    const matched = committees.find(
                                                                        (committee) => committee.name === candidate,
                                                                    );
                                                                    if (!matched) return;
                                                                    onUpdatePayload(proposal.id, {
                                                                        ...(taskPayload ?? notePayload),
                                                                        committee_id: matched.id,
                                                                        committee_name: matched.name,
                                                                    });
                                                                }}
                                                                className="inline-flex items-center gap-1 rounded-md border border-warning/40 bg-warning/10 px-2 py-0.5 text-xs text-text transition-colors hover:bg-warning/20"
                                                            >
                                                                <Landmark
                                                                    className="size-3 text-warning"
                                                                    aria-hidden={true}
                                                                />
                                                                {candidate}
                                                            </button>
                                                        ))}
                                                </div>
                                            )}

                                        {/* Quick 1-click KPI candidates directly in reading mode when ambiguous. */}
                                        {!isEditing &&
                                            kpiPayload &&
                                            !kpiPayload.kpi_id &&
                                            activeWarnings.some(
                                                (w) =>
                                                    w.code === 'ambiguous_kpi' &&
                                                    w.candidates &&
                                                    w.candidates.length > 0,
                                            ) && (
                                                <div className="flex flex-wrap gap-1.5 pt-0.5">
                                                    {activeWarnings
                                                        .filter((w) => w.code === 'ambiguous_kpi')
                                                        .flatMap((w) => w.candidates ?? [])
                                                        .map((candidate) => (
                                                            <button
                                                                key={candidate}
                                                                type="button"
                                                                disabled={committing}
                                                                onClick={() => {
                                                                    const matched = kpis.find(
                                                                        (item) => item.name === candidate,
                                                                    );
                                                                    if (!matched) return;
                                                                    onUpdatePayload(proposal.id, {
                                                                        ...kpiPayload,
                                                                        kpi_id: matched.id,
                                                                        kpi_name: matched.name,
                                                                        kpi_unit: matched.unit,
                                                                    });
                                                                }}
                                                                className="inline-flex items-center gap-1 rounded-md border border-warning/40 bg-warning/10 px-2 py-0.5 text-xs text-text transition-colors hover:bg-warning/20"
                                                            >
                                                                <Target
                                                                    className="size-3 text-warning"
                                                                    aria-hidden={true}
                                                                />
                                                                {candidate}
                                                            </button>
                                                        ))}
                                                </div>
                                            )}

                                        {/* Quick 1-click comment target candidates directly in reading mode when ambiguous. */}
                                        {!isEditing &&
                                            commentPayload &&
                                            !commentPayload.entity_id &&
                                            activeWarnings.some(
                                                (w) =>
                                                    w.code === 'ambiguous_comment_target' &&
                                                    w.candidates &&
                                                    w.candidates.length > 0,
                                            ) && (
                                                <div className="flex flex-wrap gap-1.5 pt-0.5">
                                                    {activeWarnings
                                                        .filter((w) => w.code === 'ambiguous_comment_target')
                                                        .flatMap((w) => w.candidates ?? [])
                                                        .map((candidate) => (
                                                            <button
                                                                key={candidate}
                                                                type="button"
                                                                disabled={committing}
                                                                onClick={() => {
                                                                    const matched = commentTargets.find(
                                                                        (target) =>
                                                                            target.entity_type ===
                                                                                commentPayload.entity_type &&
                                                                            target.label === candidate,
                                                                    );
                                                                    if (!matched) return;
                                                                    onUpdatePayload(proposal.id, {
                                                                        ...commentPayload,
                                                                        entity_id: matched.id,
                                                                        entity_label: matched.label,
                                                                    });
                                                                }}
                                                                className="inline-flex items-center gap-1 rounded-md border border-warning/40 bg-warning/10 px-2 py-0.5 text-xs text-text transition-colors hover:bg-warning/20"
                                                            >
                                                                <MessageSquare
                                                                    className="size-3 text-warning"
                                                                    aria-hidden={true}
                                                                />
                                                                {candidate}
                                                            </button>
                                                        ))}
                                                </div>
                                            )}

                                        {/* Existing matching items for possible_duplicate warnings: open existing or create anyway. */}
                                        {!isEditing &&
                                            !isApproved &&
                                            activeWarnings.some(
                                                (w) =>
                                                    w.code === 'possible_duplicate' &&
                                                    w.matches &&
                                                    w.matches.length > 0,
                                            ) && (
                                                <div className="grid gap-1.5 rounded-lg border border-warning/30 bg-warning/5 px-2.5 py-2 text-xs">
                                                    <span className="text-text-muted">
                                                        {t('aiPossibleDuplicateMatches')}
                                                    </span>
                                                    <div className="grid gap-1">
                                                        {activeWarnings
                                                            .filter((w) => w.code === 'possible_duplicate')
                                                            .flatMap((w) => w.matches ?? [])
                                                            .map((match) => (
                                                                <div
                                                                    key={`${match.entity_type}:${match.id}`}
                                                                    className="flex items-center justify-between gap-2"
                                                                >
                                                                    <span
                                                                        dir="auto"
                                                                        className="min-w-0 flex-1 truncate font-medium text-text"
                                                                    >
                                                                        {match.title}
                                                                    </span>
                                                                    {onOpenEntity && (
                                                                        <button
                                                                            type="button"
                                                                            disabled={committing}
                                                                            onClick={() =>
                                                                                match.entity_type ===
                                                                                    'committee_decision' &&
                                                                                match.committee_id
                                                                                    ? onOpenEntity(
                                                                                          'committee',
                                                                                          match.committee_id,
                                                                                      )
                                                                                    : onOpenEntity(
                                                                                          match.entity_type,
                                                                                          match.id,
                                                                                      )
                                                                            }
                                                                            className="inline-flex shrink-0 items-center gap-1 rounded-md px-1.5 py-0.5 font-medium text-accent transition-colors hover:bg-accent/10 disabled:opacity-50"
                                                                        >
                                                                            <span>{t('aiOpenExisting')}</span>
                                                                            <ArrowUpRight
                                                                                className="size-3"
                                                                                aria-hidden={true}
                                                                            />
                                                                        </button>
                                                                    )}
                                                                </div>
                                                            ))}
                                                    </div>
                                                    {!isSelected && (
                                                        <div className="flex items-center justify-end pt-0.5">
                                                            <button
                                                                type="button"
                                                                disabled={committing}
                                                                onClick={() => onToggleSelect(proposal.id)}
                                                                className="rounded-md border border-border/80 bg-surface px-2 py-0.5 font-medium text-text transition-colors hover:bg-muted disabled:opacity-50"
                                                            >
                                                                {t('aiCreateAnyway')}
                                                            </button>
                                                        </div>
                                                    )}
                                                </div>
                                            )}

                                        {!isEditing && kpiPayload?.note && (
                                            <p
                                                dir="auto"
                                                className="line-clamp-2 text-xs leading-relaxed text-text-muted"
                                            >
                                                {kpiPayload.note}
                                            </p>
                                        )}

                                        {!isEditing && commentPayload?.body && (
                                            <p
                                                dir="auto"
                                                className="line-clamp-3 text-xs leading-relaxed text-text-muted"
                                            >
                                                {commentPayload.body}
                                            </p>
                                        )}

                                        {!isEditing && notePayload?.content && (
                                            <p
                                                dir="auto"
                                                className="line-clamp-2 text-xs leading-relaxed text-text-muted"
                                            >
                                                {notePayload.content
                                                    .replace(/^#{1,6}\s+/gmu, '')
                                                    .replace(/[*_`>-]/gu, ' ')
                                                    .replace(/\s+/gu, ' ')
                                                    .trim()}
                                            </p>
                                        )}

                                        {tagsPayload && (
                                            <div className="pt-1">
                                                <TagsProposalEditor
                                                    payload={tagsPayload}
                                                    disabled={isApproved || committing}
                                                    onChange={(next) => onUpdatePayload(proposal.id, next)}
                                                />
                                            </div>
                                        )}

                                        {isEditing && notePayload && (
                                            <CreateNoteProposalEditor
                                                payload={notePayload}
                                                committees={committees}
                                                availableTags={availableTags}
                                                today={today}
                                                disabled={committing}
                                                onChange={(next) => onUpdatePayload(proposal.id, next)}
                                                onConfirmDate={() => markDateConfirmed(proposal.id)}
                                                onDone={() => toggleEdit(proposal.id)}
                                            />
                                        )}

                                        {isEditing && taskPayload && (
                                            <TaskProposalEditor
                                                payload={taskPayload}
                                                people={people}
                                                committees={committees}
                                                today={today}
                                                disabled={committing}
                                                onChange={(next) => onUpdatePayload(proposal.id, next)}
                                                onDone={() => toggleEdit(proposal.id)}
                                            />
                                        )}

                                        {isEditing && decisionPayload && (
                                            <DecisionProposalEditor
                                                payload={decisionPayload}
                                                today={today}
                                                disabled={committing}
                                                onChange={(next) => onUpdatePayload(proposal.id, next)}
                                                onConfirmDate={() => markDateConfirmed(proposal.id)}
                                                onDone={() => toggleEdit(proposal.id)}
                                            />
                                        )}

                                        {isEditing && kpiPayload && (
                                            <KpiReadingProposalEditor
                                                payload={kpiPayload}
                                                kpis={kpis}
                                                today={today}
                                                disabled={committing}
                                                onChange={(next) => onUpdatePayload(proposal.id, next)}
                                                onConfirmDate={() => markDateConfirmed(proposal.id)}
                                                onDone={() => toggleEdit(proposal.id)}
                                            />
                                        )}

                                        {isEditing && commentPayload && (
                                            <CommentProposalEditor
                                                payload={commentPayload}
                                                commentTargets={commentTargets}
                                                disabled={committing}
                                                onChange={(next) => onUpdatePayload(proposal.id, next)}
                                                onDone={() => toggleEdit(proposal.id)}
                                            />
                                        )}

                                        {quoteOpen && proposal.source_quote && (
                                            <blockquote
                                                dir="auto"
                                                className="mt-1 rounded-lg border-s-2 border-accent/50 bg-surface/60 px-3 py-1.5 text-xs leading-relaxed text-text-muted"
                                            >
                                                “{proposal.source_quote}”
                                            </blockquote>
                                        )}
                                    </div>
                                </div>
                            </article>
                        );
                    })}
                </div>
            )}

            <footer className="flex flex-wrap items-center justify-between gap-2 border-t border-border/60 pt-3">
                <Button type="button" variant="ghost" size="sm" disabled={loading || committing} onClick={onRedraft}>
                    <RotateCcw className="size-3.5" aria-hidden={true} />
                    {t('aiRedraft')}
                </Button>
                <div className="flex flex-wrap items-center gap-2">
                    {showSaveForLaterButton && pendingProposals.length > 0 && (
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            disabled={loading || committing}
                            onClick={onSaveForLater}
                        >
                            {t('aiSaveForLater')}
                        </Button>
                    )}
                    <Button type="button" size="sm" disabled={!canCommit} onClick={onCommit}>
                        {committing ? t('aiApplying') : t('aiCommitSelected', { count: selectedCount })}
                    </Button>
                </div>
            </footer>
        </section>
    );
}

function FieldLabel({ htmlFor, children }: { htmlFor?: string; children: string }) {
    return (
        <label htmlFor={htmlFor} className="text-xs font-medium text-text-muted">
            {children}
        </label>
    );
}

function TaskProposalEditor({
    payload,
    people,
    committees,
    today,
    disabled,
    onChange,
    onDone,
}: {
    payload: TaskProposalPayload;
    people: AssigneeOption[];
    committees: CommitteeOption[];
    today: string;
    disabled: boolean;
    onChange: (next: Record<string, unknown>) => void;
    onDone: () => void;
}) {
    const t = useTranslations('notes');
    const titleId = useId();
    const ownerId = useId();
    const dueDateId = useId();
    const priorityId = useId();
    const committeeId = useId();

    const ownerName = people.find((person) => person.id === payload.owner_id)?.full_name;
    const committeeName = committees.find((committee) => committee.id === payload.committee_id)?.name;
    const priorityLabel = payload.priority ? t(`aiPriority_${payload.priority}` as never) : t('aiProposalNoPriority');

    return (
        <div className="grid gap-3 border-t border-border/50 pt-3">
            <div className="grid gap-1">
                <FieldLabel htmlFor={titleId}>{t('aiProposalTaskTitle')}</FieldLabel>
                <Input
                    id={titleId}
                    dir="auto"
                    aria-label={t('aiProposalTaskTitle')}
                    value={payload.title ?? ''}
                    disabled={disabled}
                    maxLength={500}
                    onChange={(event) => onChange({ ...payload, title: event.target.value })}
                />
            </div>

            <div className="grid gap-2.5 sm:grid-cols-2">
                <div className="grid gap-1">
                    <FieldLabel htmlFor={ownerId}>{t('aiProposalOwner')}</FieldLabel>
                    <Select
                        value={payload.owner_id ?? ''}
                        disabled={disabled}
                        onValueChange={(nextId) => {
                            const selectedId = nextId || null;
                            const matched = people.find((person) => person.id === selectedId);
                            onChange({
                                ...payload,
                                owner_id: selectedId,
                                owner_name: matched?.full_name ?? null,
                            });
                        }}
                    >
                        <SelectTrigger id={ownerId} size="sm" aria-label={t('aiProposalOwner')}>
                            <SelectValue>{ownerName ?? t('aiProposalUnassigned')}</SelectValue>
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="">{t('aiProposalUnassigned')}</SelectItem>
                            {people.map((person) => (
                                <SelectItem key={person.id} value={person.id}>
                                    {person.full_name}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                </div>

                <div className="grid gap-1">
                    <FieldLabel htmlFor={dueDateId}>{t('aiProposalDueDate')}</FieldLabel>
                    <DatePicker
                        id={dueDateId}
                        size="sm"
                        value={payload.due_date ?? null}
                        onChange={(nextDate) => onChange({ ...payload, due_date: nextDate })}
                        label={t('aiProposalDueDate')}
                        today={today}
                        clearable={true}
                    />
                </div>

                <div className="grid gap-1">
                    <FieldLabel htmlFor={priorityId}>{t('aiProposalPriority')}</FieldLabel>
                    <Select
                        value={payload.priority ?? ''}
                        disabled={disabled}
                        onValueChange={(nextPriority) => onChange({ ...payload, priority: nextPriority || null })}
                    >
                        <SelectTrigger id={priorityId} size="sm" aria-label={t('aiProposalPriority')}>
                            <SelectValue>{priorityLabel}</SelectValue>
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="">{t('aiProposalNoPriority')}</SelectItem>
                            {PRIORITIES.map((level) => (
                                <SelectItem key={level} value={level}>
                                    {t(`aiPriority_${level}` as never)}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                </div>

                {committees.length > 0 && (
                    <div className="grid gap-1">
                        <FieldLabel htmlFor={committeeId}>{t('aiProposalCommittee')}</FieldLabel>
                        <Select
                            value={payload.committee_id ?? ''}
                            disabled={disabled}
                            onValueChange={(nextId) => {
                                const selectedId = nextId || null;
                                const matched = committees.find((committee) => committee.id === selectedId);
                                onChange({
                                    ...payload,
                                    committee_id: selectedId,
                                    committee_name: matched?.name ?? null,
                                });
                            }}
                        >
                            <SelectTrigger id={committeeId} size="sm" aria-label={t('aiProposalCommittee')}>
                                <SelectValue>{committeeName ?? t('aiProposalNoCommittee')}</SelectValue>
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="">{t('aiProposalNoCommittee')}</SelectItem>
                                {committees.map((committee) => (
                                    <SelectItem key={committee.id} value={committee.id}>
                                        {committee.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </div>
                )}
            </div>

            <div className="flex justify-end">
                <Button type="button" variant="ghost" size="sm" onClick={onDone}>
                    {t('aiDoneEditing')}
                </Button>
            </div>
        </div>
    );
}

function DecisionProposalEditor({
    payload,
    today,
    disabled,
    onChange,
    onConfirmDate,
    onDone,
}: {
    payload: DecisionProposalPayload;
    today: string;
    disabled: boolean;
    onChange: (next: Record<string, unknown>) => void;
    onConfirmDate: () => void;
    onDone: () => void;
}) {
    const t = useTranslations('notes');
    const titleId = useId();
    const rationaleId = useId();
    const dateId = useId();

    return (
        <div className="grid gap-3 border-t border-border/50 pt-3">
            <div className="grid gap-1">
                <FieldLabel htmlFor={titleId}>{t('aiProposalDecisionTitle')}</FieldLabel>
                <Input
                    id={titleId}
                    dir="auto"
                    aria-label={t('aiProposalDecisionTitle')}
                    value={payload.title ?? ''}
                    disabled={disabled}
                    maxLength={500}
                    onChange={(event) => onChange({ ...payload, title: event.target.value })}
                />
            </div>

            <div className="grid gap-2.5 sm:grid-cols-[minmax(0,1fr)_11rem]">
                <div className="grid gap-1">
                    <FieldLabel htmlFor={rationaleId}>{t('aiProposalRationale')}</FieldLabel>
                    <Input
                        id={rationaleId}
                        dir="auto"
                        aria-label={t('aiProposalRationale')}
                        placeholder={t('aiProposalRationalePlaceholder')}
                        value={payload.rationale ?? ''}
                        disabled={disabled}
                        onChange={(event) => onChange({ ...payload, rationale: event.target.value || null })}
                    />
                </div>
                <div className="grid gap-1">
                    <FieldLabel htmlFor={dateId}>{t('aiProposalDecisionDate')}</FieldLabel>
                    <DatePicker
                        id={dateId}
                        size="sm"
                        value={payload.decision_date ?? null}
                        onChange={(nextDate) => {
                            if (nextDate) onConfirmDate();
                            onChange({ ...payload, decision_date: nextDate });
                        }}
                        label={t('aiProposalDecisionDate')}
                        today={today}
                        clearable={true}
                    />
                </div>
            </div>

            <div className="flex justify-end">
                <Button type="button" variant="ghost" size="sm" onClick={onDone}>
                    {t('aiDoneEditing')}
                </Button>
            </div>
        </div>
    );
}

function TagsProposalEditor({
    payload,
    disabled,
    onChange,
}: {
    payload: NoteTagsProposalPayload;
    disabled: boolean;
    onChange: (next: Record<string, unknown>) => void;
}) {
    const t = useTranslations('notes');
    const selectedTagsCount = payload.tags.filter((tag) => tag.selected).length;

    const toggleTag = (name: string) => {
        const nextTags = payload.tags.map((tag) => {
            if (tag.name !== name) return tag;
            if (!tag.selected && selectedTagsCount >= payload.remaining_slots) return tag;
            return { ...tag, selected: !tag.selected };
        });
        onChange({ ...payload, tags: nextTags });
    };

    return (
        <div className="grid gap-1.5">
            <div className="flex flex-wrap gap-1.5">
                {payload.tags.map((tag) => {
                    const overCap = !tag.selected && selectedTagsCount >= payload.remaining_slots;
                    return (
                        <button
                            key={tag.name}
                            type="button"
                            disabled={disabled || overCap}
                            aria-pressed={tag.selected}
                            onClick={() => toggleTag(tag.name)}
                            className={cn(
                                'inline-flex min-h-8 items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-xs transition-colors disabled:opacity-50',
                                tag.selected
                                    ? 'border-accent bg-accent/15 font-medium text-text'
                                    : 'border-border bg-bg text-text-muted hover:border-border-strong',
                            )}
                        >
                            <span>#{tag.name}</span>
                            <span className="text-[10px] text-text-muted">
                                {tag.is_existing ? t('aiTagExisting') : t('aiTagNew')}
                            </span>
                        </button>
                    );
                })}
            </div>
            <p className="text-xs text-text-muted">
                {t('aiTagSlotsRemaining', { count: Math.max(0, payload.remaining_slots - selectedTagsCount) })}
            </p>
        </div>
    );
}

function CreateNoteProposalEditor({
    payload,
    committees,
    availableTags,
    today,
    disabled,
    onChange,
    onConfirmDate,
    onDone,
}: {
    payload: CreateNoteProposalPayload;
    committees: CommitteeOption[];
    availableTags: string[];
    today: string;
    disabled: boolean;
    onChange: (next: Record<string, unknown>) => void;
    onConfirmDate: () => void;
    onDone: () => void;
}) {
    const t = useTranslations('notes');
    const titleId = useId();
    const contentId = useId();
    const dateId = useId();
    const committeeId = useId();

    const tags = payload.tags ?? [];
    const committeeName = committees.find((committee) => committee.id === payload.committee_id)?.name;

    return (
        <div className="grid gap-3 border-t border-border/50 pt-3">
            <div className="grid gap-1">
                <FieldLabel htmlFor={titleId}>{t('aiProposalNoteTitle')}</FieldLabel>
                <Input
                    id={titleId}
                    dir="auto"
                    aria-label={t('aiProposalNoteTitle')}
                    value={payload.title ?? ''}
                    disabled={disabled}
                    maxLength={500}
                    onChange={(event) => onChange({ ...payload, title: event.target.value })}
                />
            </div>

            <div className="grid gap-1">
                <FieldLabel htmlFor={contentId}>{t('aiProposalNoteContent')}</FieldLabel>
                <Textarea
                    id={contentId}
                    dir="auto"
                    rows={5}
                    aria-label={t('aiProposalNoteContent')}
                    value={payload.content ?? ''}
                    disabled={disabled}
                    onChange={(event) => onChange({ ...payload, content: event.target.value })}
                />
            </div>

            <div className="grid gap-2.5 sm:grid-cols-2">
                <div className="grid gap-1">
                    <FieldLabel htmlFor={dateId}>{t('aiProposalNoteDate')}</FieldLabel>
                    <DatePicker
                        id={dateId}
                        size="sm"
                        value={payload.note_date ?? null}
                        onChange={(nextDate) => {
                            if (nextDate) onConfirmDate();
                            onChange({ ...payload, note_date: nextDate });
                        }}
                        label={t('aiProposalNoteDate')}
                        today={today}
                        clearable={true}
                    />
                </div>

                {committees.length > 0 && (
                    <div className="grid gap-1">
                        <FieldLabel htmlFor={committeeId}>{t('aiProposalCommittee')}</FieldLabel>
                        <Select
                            value={payload.committee_id ?? ''}
                            disabled={disabled}
                            onValueChange={(nextId) => {
                                const selectedId = nextId || null;
                                const matched = committees.find((committee) => committee.id === selectedId);
                                onChange({
                                    ...payload,
                                    committee_id: selectedId,
                                    committee_name: matched?.name ?? null,
                                });
                            }}
                        >
                            <SelectTrigger id={committeeId} size="sm" aria-label={t('aiProposalCommittee')}>
                                <SelectValue>{committeeName ?? t('aiProposalNoCommittee')}</SelectValue>
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="">{t('aiProposalNoCommittee')}</SelectItem>
                                {committees.map((committee) => (
                                    <SelectItem key={committee.id} value={committee.id}>
                                        {committee.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </div>
                )}
            </div>

            <div className="grid gap-1">
                <FieldLabel>{t('aiKindTags')}</FieldLabel>
                <fieldset disabled={disabled} className="rounded-xl border border-border/60 bg-surface/60 px-2 py-0.5">
                    <TagField
                        tags={tags}
                        suggestions={availableTags}
                        save={(nextTags) => onChange({ ...payload, tags: nextTags })}
                    />
                </fieldset>
            </div>

            <div className="flex justify-end">
                <Button type="button" variant="ghost" size="sm" onClick={onDone}>
                    {t('aiDoneEditing')}
                </Button>
            </div>
        </div>
    );
}

function KpiReadingProposalEditor({
    payload,
    kpis,
    today,
    disabled,
    onChange,
    onConfirmDate,
    onDone,
}: {
    payload: KpiReadingProposalPayload;
    kpis: KpiOption[];
    today: string;
    disabled: boolean;
    onChange: (next: Record<string, unknown>) => void;
    onConfirmDate: () => void;
    onDone: () => void;
}) {
    const t = useTranslations('notes');
    const kpiSelectId = useId();
    const valueId = useId();
    const dateId = useId();
    const noteId = useId();

    const selectedKpi = kpis.find((item) => item.id === payload.kpi_id);

    return (
        <div className="grid gap-3 border-t border-border/50 pt-3">
            <div className="grid gap-2.5 sm:grid-cols-2">
                <div className="grid gap-1">
                    <FieldLabel htmlFor={kpiSelectId}>{t('aiProposalKpi')}</FieldLabel>
                    <Select
                        value={payload.kpi_id ?? ''}
                        disabled={disabled}
                        onValueChange={(nextId) => {
                            const matched = kpis.find((item) => item.id === nextId);
                            onChange({
                                ...payload,
                                kpi_id: matched?.id ?? null,
                                kpi_name: matched?.name ?? null,
                                kpi_unit: matched?.unit ?? null,
                            });
                        }}
                    >
                        <SelectTrigger id={kpiSelectId} size="sm" aria-label={t('aiProposalKpi')}>
                            <SelectValue>{selectedKpi?.name ?? t('aiProposalChooseKpi')}</SelectValue>
                        </SelectTrigger>
                        <SelectContent>
                            {kpis.map((item) => (
                                <SelectItem key={item.id} value={item.id}>
                                    {item.name}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                </div>

                <div className="grid gap-1">
                    <FieldLabel htmlFor={dateId}>{t('aiProposalReadingDate')}</FieldLabel>
                    <DatePicker
                        id={dateId}
                        size="sm"
                        value={payload.reading_date ?? null}
                        onChange={(nextDate) => {
                            if (nextDate) onConfirmDate();
                            onChange({ ...payload, reading_date: nextDate });
                        }}
                        label={t('aiProposalReadingDate')}
                        today={today}
                        clearable={false}
                    />
                </div>
            </div>

            <div className="grid gap-2.5 sm:grid-cols-[11rem_minmax(0,1fr)]">
                <div className="grid gap-1">
                    <FieldLabel htmlFor={valueId}>{t('aiProposalReadingValue')}</FieldLabel>
                    <Input
                        id={valueId}
                        dir="ltr"
                        inputMode="decimal"
                        aria-label={t('aiProposalReadingValue')}
                        value={payload.value ?? ''}
                        disabled={disabled}
                        onChange={(event) => onChange({ ...payload, value: event.target.value })}
                    />
                </div>
                <div className="grid gap-1">
                    <FieldLabel htmlFor={noteId}>{t('aiProposalReadingNote')}</FieldLabel>
                    <Input
                        id={noteId}
                        dir="auto"
                        aria-label={t('aiProposalReadingNote')}
                        value={payload.note ?? ''}
                        disabled={disabled}
                        maxLength={2000}
                        onChange={(event) => onChange({ ...payload, note: event.target.value || null })}
                    />
                </div>
            </div>

            <label className="inline-flex cursor-pointer items-center gap-2 text-xs text-text">
                <Checkbox
                    checked={Boolean(payload.overwrite)}
                    disabled={disabled}
                    onCheckedChange={(checked) => onChange({ ...payload, overwrite: checked === true })}
                />
                <span>{t('aiProposalReplaceReading')}</span>
            </label>

            <div className="flex justify-end">
                <Button type="button" variant="ghost" size="sm" onClick={onDone}>
                    {t('aiDoneEditing')}
                </Button>
            </div>
        </div>
    );
}

function CommentProposalEditor({
    payload,
    commentTargets,
    disabled,
    onChange,
    onDone,
}: {
    payload: CommentProposalPayload;
    commentTargets: CommentTargetOption[];
    disabled: boolean;
    onChange: (next: Record<string, unknown>) => void;
    onDone: () => void;
}) {
    const t = useTranslations('notes');
    const targetId = useId();
    const bodyId = useId();

    const scopedTargets = commentTargets.filter((item) => item.entity_type === payload.entity_type);
    const selectedTarget = scopedTargets.find((item) => item.id === payload.entity_id);

    return (
        <div className="grid gap-3 border-t border-border/50 pt-3">
            {scopedTargets.length > 0 && (
                <div className="grid gap-1">
                    <FieldLabel htmlFor={targetId}>{t('aiProposalCommentTarget')}</FieldLabel>
                    <Select
                        value={payload.entity_id ?? ''}
                        disabled={disabled}
                        onValueChange={(nextId) => {
                            const matched = scopedTargets.find((item) => item.id === nextId);
                            onChange({
                                ...payload,
                                entity_id: matched?.id ?? null,
                                entity_label: matched?.label ?? null,
                            });
                        }}
                    >
                        <SelectTrigger id={targetId} size="sm" aria-label={t('aiProposalCommentTarget')}>
                            <SelectValue>{selectedTarget?.label ?? t('aiProposalChooseTarget')}</SelectValue>
                        </SelectTrigger>
                        <SelectContent>
                            {scopedTargets.map((item) => (
                                <SelectItem key={item.id} value={item.id}>
                                    {item.label}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                </div>
            )}

            <div className="grid gap-1">
                <FieldLabel htmlFor={bodyId}>{t('aiProposalCommentBody')}</FieldLabel>
                <Textarea
                    id={bodyId}
                    dir="auto"
                    rows={3}
                    maxLength={1000}
                    aria-label={t('aiProposalCommentBody')}
                    value={payload.body ?? ''}
                    disabled={disabled}
                    onChange={(event) => onChange({ ...payload, body: event.target.value })}
                />
            </div>

            <div className="flex justify-end">
                <Button type="button" variant="ghost" size="sm" onClick={onDone}>
                    {t('aiDoneEditing')}
                </Button>
            </div>
        </div>
    );
}
