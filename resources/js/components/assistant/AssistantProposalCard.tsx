import {
    AlertTriangle,
    ArrowRight,
    Calendar,
    Check,
    CheckCircle2,
    CheckSquare,
    FileEdit,
    FileText,
    Gauge,
    MessageSquarePlus,
    Pencil,
    RotateCcw,
    X,
} from 'lucide-react';
import { useMemo, useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { cn } from '@/lib/cn';

import { CitationChip } from './CitationChip';
import type { AssistantProposalKind, AssistantProposalView, CitationRef, ProposalAssigneeOption } from './types';

type Props = {
    turnId: string;
    proposals: AssistantProposalView[];
    assignees?: ProposalAssigneeOption[] | undefined;
    busyIds?: ReadonlySet<string> | undefined;
    busyAll?: boolean | undefined;
    onApply: (proposal: AssistantProposalView, edits?: Record<string, unknown>) => void;
    onDiscard: (proposal: AssistantProposalView) => void;
    onApplyAll: (turnId: string, editsById: Record<string, Record<string, unknown>>) => void;
    onOpenCitation: (citation: CitationRef, trigger: HTMLElement) => void;
};

function kindIcon(kind: AssistantProposalKind) {
    switch (kind) {
        case 'create_task':
            return CheckSquare;
        case 'update_task':
            return Pencil;
        case 'complete_task':
            return CheckCircle2;
        case 'reopen_task':
            return RotateCcw;
        case 'draft_note':
            return FileText;
        case 'update_note':
            return FileEdit;
        case 'add_kpi_reading':
            return Gauge;
        case 'add_comment':
            return MessageSquarePlus;
    }
}

function asString(value: unknown): string {
    if (typeof value === 'string') return value;
    if (typeof value === 'number') return String(value);
    return '';
}

function effectivePayload(
    proposal: AssistantProposalView,
    draftEdits?: Record<string, unknown>,
): Record<string, unknown> {
    return draftEdits ? { ...proposal.payload, ...draftEdits } : proposal.payload;
}

function hasUnresolvedBlocker(proposal: AssistantProposalView, draftEdits?: Record<string, unknown>): boolean {
    if (proposal.status !== 'pending') return false;
    const merged = effectivePayload(proposal, draftEdits);
    for (const warning of proposal.warnings) {
        if (!warning.blocking) continue;
        if (warning.code === 'ambiguous_owner') {
            if (!asString(merged.owner_id).trim()) return true;
        } else if (warning.code === 'missing_required') {
            const field = warning.field ?? '';
            if (field && !asString(merged[field]).trim()) return true;
        } else {
            return true;
        }
    }
    return false;
}

type RowProps = {
    proposal: AssistantProposalView;
    grouped: boolean;
    assignees: ProposalAssigneeOption[];
    edits: Record<string, unknown> | undefined;
    onEditsChange: (next: Record<string, unknown>) => void;
    busy: boolean;
    onApply: () => void;
    onDiscard: () => void;
    onOpenCitation: (citation: CitationRef, trigger: HTMLElement) => void;
};

function ProposalRow({
    proposal,
    grouped,
    assignees,
    edits,
    onEditsChange,
    busy,
    onApply,
    onDiscard,
    onOpenCitation,
}: RowProps) {
    const t = useTranslations('assistant');
    const [editing, setEditing] = useState(false);

    const Icon = kindIcon(proposal.kind);
    const merged = useMemo(() => effectivePayload(proposal, edits), [proposal, edits]);
    const before = proposal.before_snapshot;
    const isPending = proposal.status === 'pending';
    const isBlocked = hasUnresolvedBlocker(proposal, edits);
    const canEditFields = isPending && proposal.kind !== 'complete_task' && proposal.kind !== 'reopen_task';

    const updateField = (key: string, value: unknown) => {
        onEditsChange({ ...edits, [key]: value });
    };

    const statusBadge = () => {
        switch (proposal.status) {
            case 'applied':
                return (
                    <span className="inline-flex items-center gap-1 rounded-full bg-status-good/15 px-2.5 py-0.5 text-[11px] font-medium text-status-good-ink">
                        <Check className="size-3" aria-hidden={true} />
                        {t('proposalState_applied')}
                    </span>
                );
            case 'undone':
                return (
                    <span className="inline-flex items-center gap-1 rounded-full bg-text/[0.07] px-2.5 py-0.5 text-[11px] font-medium text-text-muted">
                        <RotateCcw className="size-3" aria-hidden={true} />
                        {t('proposalState_undone')}
                    </span>
                );
            case 'discarded':
                return (
                    <span className="inline-flex items-center gap-1 rounded-full bg-text/[0.06] px-2.5 py-0.5 text-[11px] font-medium text-text-faint">
                        <X className="size-3" aria-hidden={true} />
                        {t('proposalState_discarded')}
                    </span>
                );
            case 'stale':
                return (
                    <span className="inline-flex items-center gap-1 rounded-full bg-status-warn/15 px-2.5 py-0.5 text-[11px] font-medium text-status-warn-ink">
                        <AlertTriangle className="size-3" aria-hidden={true} />
                        {t('proposalState_stale')}
                    </span>
                );
            case 'failed':
                return (
                    <span className="inline-flex items-center gap-1 rounded-full bg-danger/12 px-2.5 py-0.5 text-[11px] font-medium text-danger">
                        <AlertTriangle className="size-3" aria-hidden={true} />
                        {t('proposalState_failed')}
                    </span>
                );
            default:
                return null;
        }
    };

    const chipRef = proposal.result ?? proposal.target;
    const ownerDisplay = (() => {
        const pickedId = asString(merged.owner_id);
        if (pickedId) {
            const fromAssignees = assignees.find((a) => a.id === pickedId)?.name;
            if (fromAssignees) return fromAssignees;
            const fromCandidate = proposal.warnings
                .flatMap((w) => w.candidates ?? [])
                .find((c) => c.id === pickedId)?.label;
            if (fromCandidate) return fromCandidate;
        }
        return asString(merged.owner_name);
    })();

    const renderDiffLine = (label: string, fromVal: string, toVal: string) => (
        <div key={label} className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5 text-[13px]">
            <span className="text-xs font-medium text-text-faint">{label}:</span>
            <span className="text-text-muted line-through decoration-text-faint/60">{fromVal || '—'}</span>
            <ArrowRight className="size-3 shrink-0 self-center text-text-faint rtl:rotate-180" aria-hidden={true} />
            <span className="font-medium text-text">{toVal || '—'}</span>
        </div>
    );

    const renderSimpleLine = (label: string, value: string, missing = false) => (
        <div key={label} className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5 text-[13px]">
            <span className="text-xs font-medium text-text-faint">{label}:</span>
            {missing ? (
                <span className="font-medium text-danger">{t('proposalMissingField')}</span>
            ) : (
                <span className="font-medium text-text">{value}</span>
            )}
        </div>
    );

    const renderFields = () => {
        switch (proposal.kind) {
            case 'create_task': {
                const title = asString(merged.title).trim();
                const due = asString(merged.due_date);
                const priority = asString(merged.priority);
                const committee = asString(merged.committee_name);
                const desc = asString(merged.description);
                return (
                    <div className="space-y-1.5">
                        {renderSimpleLine(t('proposalField_title'), title, !title)}
                        {ownerDisplay && renderSimpleLine(t('proposalField_owner'), ownerDisplay)}
                        {due && renderSimpleLine(t('proposalField_dueDate'), due)}
                        {priority && renderSimpleLine(t('proposalField_priority'), t(`priority_${priority}`))}
                        {committee && renderSimpleLine(t('proposalField_committee'), committee)}
                        {desc && renderSimpleLine(t('proposalField_description'), desc)}
                    </div>
                );
            }
            case 'update_task': {
                const rows: React.ReactNode[] = [];
                if ('title' in merged) {
                    rows.push(renderDiffLine(t('proposalField_title'), asString(before.title), asString(merged.title)));
                }
                if ('owner_id' in merged || 'owner_name' in merged) {
                    rows.push(renderDiffLine(t('proposalField_owner'), asString(before.owner_name), ownerDisplay));
                }
                if ('due_date' in merged) {
                    rows.push(
                        renderDiffLine(
                            t('proposalField_dueDate'),
                            asString(before.due_date),
                            asString(merged.due_date),
                        ),
                    );
                }
                if ('priority' in merged) {
                    const prevP = asString(before.priority);
                    const nextP = asString(merged.priority);
                    rows.push(
                        renderDiffLine(
                            t('proposalField_priority'),
                            prevP ? t(`priority_${prevP}`) : '—',
                            nextP ? t(`priority_${nextP}`) : '—',
                        ),
                    );
                }
                if ('status' in merged) {
                    rows.push(
                        renderDiffLine(t('proposalField_status'), asString(before.status), asString(merged.status)),
                    );
                }
                if ('description' in merged) {
                    rows.push(
                        renderDiffLine(
                            t('proposalField_description'),
                            asString(before.description),
                            asString(merged.description),
                        ),
                    );
                }
                return <div className="space-y-1.5">{rows}</div>;
            }
            case 'complete_task':
                return (
                    <div className="space-y-1.5">
                        {renderDiffLine(
                            t('proposalField_status'),
                            asString(before.status),
                            t('proposalStatusCompleted'),
                        )}
                    </div>
                );
            case 'reopen_task':
                return (
                    <div className="space-y-1.5">
                        {renderDiffLine(t('proposalField_status'), asString(before.status), t('proposalStatusOpen'))}
                    </div>
                );
            case 'draft_note': {
                const title = asString(merged.title).trim();
                const date = asString(merged.note_date);
                const content = asString(merged.content);
                return (
                    <div className="space-y-1.5">
                        {renderSimpleLine(t('proposalField_title'), title, !title)}
                        {date && renderSimpleLine(t('proposalField_date'), date)}
                        {content && (
                            <p className="line-clamp-3 rounded-lg bg-text/[0.03] px-3 py-2 text-xs leading-relaxed text-text-muted">
                                {content}
                            </p>
                        )}
                    </div>
                );
            }
            case 'update_note': {
                const prevTitle = asString(before.title);
                const nextTitle = asString(merged.title);
                const prevContent = asString(before.content);
                const nextContent = asString(merged.content);
                return (
                    <div className="space-y-2">
                        {nextTitle &&
                            nextTitle !== prevTitle &&
                            renderDiffLine(t('proposalField_title'), prevTitle, nextTitle)}
                        <div className="grid gap-1.5 sm:grid-cols-2">
                            <div className="rounded-lg border border-border/50 bg-text/[0.02] p-2.5">
                                <p className="mb-1 text-[11px] font-medium text-text-faint">{t('proposalBefore')}</p>
                                <p className="line-clamp-3 whitespace-pre-wrap text-xs leading-relaxed text-text-muted">
                                    {prevContent || '—'}
                                </p>
                            </div>
                            <div className="rounded-lg border border-accent/25 bg-accent/[0.05] p-2.5">
                                <p className="mb-1 text-[11px] font-medium text-accent">{t('proposalAfter')}</p>
                                <p className="line-clamp-3 whitespace-pre-wrap text-xs leading-relaxed text-text">
                                    {nextContent || '—'}
                                </p>
                            </div>
                        </div>
                    </div>
                );
            }
            case 'add_kpi_reading': {
                const val = asString(merged.value).trim();
                const date = asString(merged.reading_date);
                const note = asString(merged.note);
                const existingVal = asString(before.existing_date_value || before.current_value);
                return (
                    <div className="space-y-1.5">
                        {existingVal
                            ? renderDiffLine(t('proposalField_value'), existingVal, val || '—')
                            : renderSimpleLine(t('proposalField_value'), val, !val)}
                        {date && renderSimpleLine(t('proposalField_date'), date)}
                        {note && renderSimpleLine(t('proposalField_note'), note)}
                    </div>
                );
            }
            case 'add_comment': {
                const body = asString(merged.body).trim();
                return (
                    <div className="space-y-1.5">
                        {body ? (
                            <p className="rounded-lg bg-text/[0.03] px-3 py-2 text-[13px] leading-relaxed text-text">
                                {body}
                            </p>
                        ) : (
                            renderSimpleLine(t('proposalField_comment'), '', true)
                        )}
                    </div>
                );
            }
        }
    };

    const renderInlineEditor = () => (
        <div className="mt-2.5 space-y-2.5 rounded-xl border border-border/60 bg-bg/50 p-3">
            {(proposal.kind === 'create_task' ||
                proposal.kind === 'update_task' ||
                proposal.kind === 'draft_note' ||
                proposal.kind === 'update_note') && (
                <label className="block space-y-1">
                    <span className="text-[11px] font-medium text-text-faint">{t('proposalField_title')}</span>
                    <input
                        type="text"
                        value={asString(merged.title)}
                        onChange={(e) => updateField('title', e.target.value)}
                        className="h-9 w-full rounded-lg border border-border/70 bg-surface px-3 text-sm text-text focus:border-accent focus:outline-none"
                    />
                </label>
            )}

            {(proposal.kind === 'create_task' || proposal.kind === 'update_task') && (
                <div className="grid gap-2.5 sm:grid-cols-3">
                    <label className="block space-y-1">
                        <span className="text-[11px] font-medium text-text-faint">{t('proposalField_owner')}</span>
                        <select
                            value={asString(merged.owner_id)}
                            onChange={(e) => updateField('owner_id', e.target.value || null)}
                            className="h-9 w-full rounded-lg border border-border/70 bg-surface px-2.5 text-sm text-text focus:border-accent focus:outline-none"
                        >
                            <option value="">—</option>
                            {assignees.map((person) => (
                                <option key={person.id} value={person.id}>
                                    {person.name}
                                </option>
                            ))}
                        </select>
                    </label>
                    <label className="block space-y-1">
                        <span className="text-[11px] font-medium text-text-faint">{t('proposalField_dueDate')}</span>
                        <input
                            type="date"
                            value={asString(merged.due_date)}
                            onChange={(e) => updateField('due_date', e.target.value || null)}
                            className="h-9 w-full rounded-lg border border-border/70 bg-surface px-2.5 text-sm text-text focus:border-accent focus:outline-none"
                        />
                    </label>
                    <label className="block space-y-1">
                        <span className="text-[11px] font-medium text-text-faint">{t('proposalField_priority')}</span>
                        <select
                            value={asString(merged.priority)}
                            onChange={(e) => updateField('priority', e.target.value || null)}
                            className="h-9 w-full rounded-lg border border-border/70 bg-surface px-2.5 text-sm text-text focus:border-accent focus:outline-none"
                        >
                            <option value="">—</option>
                            <option value="low">{t('priority_low')}</option>
                            <option value="medium">{t('priority_medium')}</option>
                            <option value="high">{t('priority_high')}</option>
                            <option value="urgent">{t('priority_urgent')}</option>
                        </select>
                    </label>
                </div>
            )}

            {(proposal.kind === 'create_task' || proposal.kind === 'update_task') && (
                <label className="block space-y-1">
                    <span className="text-[11px] font-medium text-text-faint">{t('proposalField_description')}</span>
                    <textarea
                        rows={2}
                        value={asString(merged.description)}
                        onChange={(e) => updateField('description', e.target.value)}
                        className="w-full rounded-lg border border-border/70 bg-surface px-3 py-2 text-sm text-text focus:border-accent focus:outline-none"
                    />
                </label>
            )}

            {(proposal.kind === 'draft_note' || proposal.kind === 'update_note') && (
                <label className="block space-y-1">
                    <span className="text-[11px] font-medium text-text-faint">{t('proposalField_content')}</span>
                    <textarea
                        rows={4}
                        value={asString(merged.content)}
                        onChange={(e) => updateField('content', e.target.value)}
                        className="w-full rounded-lg border border-border/70 bg-surface px-3 py-2 text-sm text-text focus:border-accent focus:outline-none"
                    />
                </label>
            )}

            {proposal.kind === 'add_kpi_reading' && (
                <div className="grid gap-2.5 sm:grid-cols-2">
                    <label className="block space-y-1">
                        <span className="text-[11px] font-medium text-text-faint">{t('proposalField_value')}</span>
                        <input
                            type="text"
                            inputMode="decimal"
                            value={asString(merged.value)}
                            onChange={(e) => updateField('value', e.target.value)}
                            className="h-9 w-full rounded-lg border border-border/70 bg-surface px-3 text-sm text-text focus:border-accent focus:outline-none"
                        />
                    </label>
                    <label className="block space-y-1">
                        <span className="text-[11px] font-medium text-text-faint">{t('proposalField_date')}</span>
                        <input
                            type="date"
                            value={asString(merged.reading_date)}
                            onChange={(e) => updateField('reading_date', e.target.value)}
                            className="h-9 w-full rounded-lg border border-border/70 bg-surface px-2.5 text-sm text-text focus:border-accent focus:outline-none"
                        />
                    </label>
                    <label className="block space-y-1 sm:col-span-2">
                        <span className="text-[11px] font-medium text-text-faint">{t('proposalField_note')}</span>
                        <input
                            type="text"
                            value={asString(merged.note)}
                            onChange={(e) => updateField('note', e.target.value)}
                            className="h-9 w-full rounded-lg border border-border/70 bg-surface px-3 text-sm text-text focus:border-accent focus:outline-none"
                        />
                    </label>
                </div>
            )}

            {proposal.kind === 'add_comment' && (
                <label className="block space-y-1">
                    <span className="text-[11px] font-medium text-text-faint">{t('proposalField_comment')}</span>
                    <textarea
                        rows={3}
                        value={asString(merged.body)}
                        onChange={(e) => updateField('body', e.target.value)}
                        className="w-full rounded-lg border border-border/70 bg-surface px-3 py-2 text-sm text-text focus:border-accent focus:outline-none"
                    />
                </label>
            )}
        </div>
    );

    return (
        <div
            data-proposal-id={proposal.id}
            data-proposal-status={proposal.status}
            className={cn('space-y-3', grouped && 'p-4', proposal.status === 'discarded' && 'opacity-55')}
        >
            {/* Card header */}
            <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex min-w-0 flex-wrap items-center gap-2">
                    <span className="flex size-7 shrink-0 items-center justify-center rounded-lg bg-accent/12 text-accent">
                        <Icon className="size-3.5" aria-hidden={true} />
                    </span>
                    <span className="text-sm font-semibold text-text">{t(`proposalKind_${proposal.kind}`)}</span>
                    {chipRef && <CitationChip citation={chipRef} onOpen={onOpenCitation} />}
                </div>
                {statusBadge()}
            </div>

            {/* Fields or inline editor */}
            {editing && canEditFields ? renderInlineEditor() : renderFields()}

            {/* Warnings & ambiguity pickers */}
            {isPending && proposal.warnings.length > 0 && (
                <div className="space-y-2">
                    {proposal.warnings.map((warning, idx) => {
                        if (warning.code === 'ambiguous_owner') {
                            const selectedOwner = asString(merged.owner_id);
                            return (
                                <div
                                    key={`ambig-${idx}`}
                                    className="rounded-xl border border-status-warn/35 bg-status-warn/10 p-3 text-xs"
                                >
                                    <p className="font-medium text-status-warn-ink">{t('proposalAmbiguousOwner')}</p>
                                    {warning.candidates && warning.candidates.length > 0 && (
                                        <div className="mt-2 flex flex-wrap gap-1.5">
                                            {warning.candidates.map((cand) => {
                                                const active = selectedOwner === cand.id;
                                                return (
                                                    <button
                                                        key={cand.id}
                                                        type="button"
                                                        aria-pressed={active}
                                                        onClick={() => updateField('owner_id', cand.id)}
                                                        className={cn(
                                                            'cursor-pointer rounded-lg border px-2.5 py-1 text-xs font-medium transition-colors',
                                                            active
                                                                ? 'border-accent bg-accent text-on-accent'
                                                                : 'border-border/70 bg-surface text-text hover:border-accent/50',
                                                        )}
                                                    >
                                                        {cand.label}
                                                    </button>
                                                );
                                            })}
                                        </div>
                                    )}
                                </div>
                            );
                        }

                        if (warning.code === 'resolved_date' && warning.resolved_value) {
                            return (
                                <div
                                    key={`date-${idx}`}
                                    className="flex items-center gap-2 rounded-lg bg-accent/[0.08] px-3 py-1.5 text-xs text-text-muted"
                                >
                                    <Calendar className="size-3.5 shrink-0 text-accent" aria-hidden={true} />
                                    <span>{t('proposalResolvedDate', { date: warning.resolved_value })}</span>
                                </div>
                            );
                        }

                        if (
                            warning.code === 'possible_duplicate' &&
                            warning.duplicates &&
                            warning.duplicates.length > 0
                        ) {
                            return (
                                <div
                                    key={`dup-${idx}`}
                                    className="flex flex-wrap items-center gap-2 rounded-xl border border-status-warn/35 bg-status-warn/10 px-3 py-2 text-xs text-status-warn-ink"
                                >
                                    <AlertTriangle className="size-3.5 shrink-0" aria-hidden={true} />
                                    <span>{t('proposalPossibleDuplicate')}</span>
                                    {warning.duplicates.map((dup) => (
                                        <CitationChip
                                            key={dup.id}
                                            citation={{
                                                entity_type: dup.entity_type,
                                                id: dup.id,
                                                title: dup.title,
                                            }}
                                            onOpen={onOpenCitation}
                                        />
                                    ))}
                                </div>
                            );
                        }

                        if (warning.code === 'duplicate_reading_date') {
                            return (
                                <div
                                    key={`dup-read-${idx}`}
                                    className="flex items-center gap-2 rounded-lg border border-status-warn/35 bg-status-warn/10 px-3 py-1.5 text-xs text-status-warn-ink"
                                >
                                    <AlertTriangle className="size-3.5 shrink-0" aria-hidden={true} />
                                    <span>{t('proposalDuplicateReadingDate')}</span>
                                </div>
                            );
                        }

                        return null;
                    })}
                </div>
            )}

            {/* Stale / Failed / Undone notices */}
            {proposal.status === 'stale' && (
                <div className="rounded-xl border border-status-warn/35 bg-status-warn/10 px-3 py-2 text-xs text-status-warn-ink">
                    {t('proposalStale')}
                </div>
            )}

            {proposal.status === 'failed' && (
                <div className="rounded-xl border border-danger/35 bg-danger/10 px-3 py-2 text-xs text-danger">
                    {proposal.error_code === 'permission_denied'
                        ? t('proposalPermissionDenied')
                        : t('proposalValidationFailed')}
                </div>
            )}

            {proposal.status === 'undone' && <p className="text-xs text-text-muted">{t('proposalUndoneNotice')}</p>}

            {/* Action buttons */}
            {isPending && (
                <div className="flex flex-wrap items-center gap-2 pt-0.5">
                    {!grouped && (
                        <Button
                            type="button"
                            size="sm"
                            disabled={isBlocked || busy}
                            onClick={onApply}
                            className="h-8 rounded-lg bg-[#2563EB] px-3.5 text-xs font-medium text-white hover:bg-[#1D4ED8] disabled:opacity-45"
                        >
                            {t('proposalApply')}
                        </Button>
                    )}
                    {canEditFields && (
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            disabled={busy}
                            onClick={() => setEditing((prev) => !prev)}
                            className="h-8 rounded-lg px-3 text-xs"
                        >
                            {editing ? t('proposalDoneEditing') : t('proposalEditDetails')}
                        </Button>
                    )}
                    <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        disabled={busy}
                        onClick={onDiscard}
                        className="h-8 rounded-lg px-3 text-xs text-text-muted hover:text-text"
                    >
                        {t('proposalDiscard')}
                    </Button>
                </div>
            )}
        </div>
    );
}

/** ASST-W02, ASST-W03, ASST-W07: single or grouped multi-record Action Proposal Card (ADR 0085). */
export function AssistantProposalCard({
    turnId,
    proposals,
    assignees = [],
    busyIds,
    busyAll = false,
    onApply,
    onDiscard,
    onApplyAll,
    onOpenCitation,
}: Props) {
    const t = useTranslations('assistant');
    const [editsById, setEditsById] = useState<Record<string, Record<string, unknown>>>({});

    if (proposals.length === 0) return null;

    const grouped = proposals.length > 1;
    const pendingItems = proposals.filter((p) => p.status === 'pending');
    const anyPendingBlocked = pendingItems.some((p) => hasUnresolvedBlocker(p, editsById[p.id]));

    if (!grouped) {
        const proposal = proposals[0];
        const busy = Boolean(busyIds?.has(proposal.id));
        return (
            <div className="mt-3.5 rounded-2xl border border-border/75 bg-surface/75 p-4 shadow-xs">
                <ProposalRow
                    proposal={proposal}
                    grouped={false}
                    assignees={assignees}
                    edits={editsById[proposal.id]}
                    onEditsChange={(next) => setEditsById((prev) => ({ ...prev, [proposal.id]: next }))}
                    busy={busy}
                    onApply={() => onApply(proposal, editsById[proposal.id])}
                    onDiscard={() => onDiscard(proposal)}
                    onOpenCitation={onOpenCitation}
                />
            </div>
        );
    }

    return (
        <div className="mt-3.5 overflow-hidden rounded-2xl border border-border/75 bg-surface/75 shadow-xs">
            <div className="flex items-center justify-between gap-3 border-b border-border/50 bg-text/[0.02] px-4 py-2.5">
                <span className="text-xs font-semibold text-text">
                    {t('proposalGroupHeader', { count: proposals.length })}
                </span>
                {pendingItems.length > 0 && (
                    <Button
                        type="button"
                        size="sm"
                        disabled={anyPendingBlocked || busyAll}
                        onClick={() => onApplyAll(turnId, editsById)}
                        className="h-8 rounded-lg bg-[#2563EB] px-3.5 text-xs font-medium text-white hover:bg-[#1D4ED8] disabled:opacity-45"
                    >
                        {t('proposalApplyAll')}
                    </Button>
                )}
            </div>
            <div className="divide-y divide-border/50">
                {proposals.map((proposal) => (
                    <ProposalRow
                        key={proposal.id}
                        proposal={proposal}
                        grouped={true}
                        assignees={assignees}
                        edits={editsById[proposal.id]}
                        onEditsChange={(next) => setEditsById((prev) => ({ ...prev, [proposal.id]: next }))}
                        busy={busyAll || Boolean(busyIds?.has(proposal.id))}
                        onApply={() => onApply(proposal, editsById[proposal.id])}
                        onDiscard={() => onDiscard(proposal)}
                        onOpenCitation={onOpenCitation}
                    />
                ))}
            </div>
        </div>
    );
}
