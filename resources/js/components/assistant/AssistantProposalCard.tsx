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
    ListPlus,
    MessageSquarePlus,
    Pencil,
    RotateCcw,
    Target,
    UserRound,
    X,
} from 'lucide-react';
import { useMemo, useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { DatePicker } from '@/components/DatePicker';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { Textarea } from '@/components/Textarea';
import { cn } from '@/lib/cn';
import { usePlainDate } from '@/lib/format';
import { DueDateField, OwnerSelect, PrioritySelect } from '@/pages/tasks/TaskPickers';
import type { Assignee, TaskPriority } from '@/pages/tasks/types';

import { CitationChip } from './CitationChip';
import { isFigure, ProposalSubtasks, ProposalTargets, type SubtaskRow, type TargetRow } from './ProposalLists';
import type { AssistantProposalKind, AssistantProposalView, AssistantProposalWarning, CitationRef } from './types';

type Props = {
    turnId: string;
    proposals: AssistantProposalView[];
    assignees?: Assignee[] | undefined;
    /** Today where the office works, `YYYY-MM-DD`. */
    today: string;
    busyIds?: ReadonlySet<string> | undefined;
    busyAll?: boolean | undefined;
    onApply: (proposal: AssistantProposalView, edits?: Record<string, unknown>) => void;
    onDiscard: (proposal: AssistantProposalView) => void;
    onApplyAll: (turnId: string, editsById: Record<string, Record<string, unknown>>) => void;
    onOpenCitation: (citation: CitationRef, trigger: HTMLElement) => void;
    /** ASST-C05: during a call the card is applied, or left for after it. */
    onLater?: (() => void) | undefined;
};

const NEEDS_TAP: AssistantProposalKind[] = ['add_kpi_reading', 'update_kpi_owner', 'set_kpi_targets'];

/** ASST-C05: figures, and several changes at once, are never applied by voice. */
function needsTap(proposals: AssistantProposalView[]): boolean {
    return proposals.length !== 1 || proposals.some((proposal) => NEEDS_TAP.includes(proposal.kind));
}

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
        case 'create_subtask':
            return ListPlus;
        case 'update_kpi_owner':
            return UserRound;
        case 'set_kpi_targets':
            return Target;
    }
}

function asString(value: unknown): string {
    if (typeof value === 'string') return value;
    if (typeof value === 'number') return String(value);
    return '';
}

const rowsOf = <T,>(value: unknown) => (Array.isArray(value) ? value : []) as T[];

function effectivePayload(
    proposal: AssistantProposalView,
    draftEdits?: Record<string, unknown>,
): Record<string, unknown> {
    return draftEdits ? { ...proposal.payload, ...draftEdits } : proposal.payload;
}

/** Counted in characters, as the server does, and not in the browser's UTF-16 units. */
function isTooLong(warning: AssistantProposalWarning, merged: Record<string, unknown>): boolean {
    return Array.from(asString(merged[warning.field ?? '']).trim()).length > Number(warning.resolved_value);
}

function hasUnresolvedBlocker(proposal: AssistantProposalView, draftEdits?: Record<string, unknown>): boolean {
    if (proposal.status !== 'pending') return false;
    if (proposal.hidden) return true;
    const merged = effectivePayload(proposal, draftEdits);
    if (proposal.kind === 'set_kpi_targets') {
        const targets = rowsOf<TargetRow>(merged.targets);
        return targets.length === 0 || targets.some((row) => !isFigure(row.target_value));
    }
    if (proposal.kind === 'update_kpi_owner' && !asString(merged.owner_id)) return true;
    if (proposal.kind === 'update_task' && 'title' in merged && !asString(merged.title).trim()) return true;
    if (rowsOf<SubtaskRow>(merged.subtasks).some((row) => !row.title.trim())) return true;
    if (proposal.kind === 'add_kpi_reading' && !asString(merged.reading_date)) return true;
    for (const warning of proposal.warnings) {
        if (!warning.blocking) continue;
        if (warning.code === 'ambiguous_owner') {
            if (!asString(merged.owner_id).trim()) return true;
        } else if (warning.code === 'missing_required') {
            const field = warning.field ?? '';
            if (field && !asString(merged[field]).trim()) return true;
        } else if (warning.code === 'too_long') {
            if (isTooLong(warning, merged)) return true;
        } else {
            return true;
        }
    }
    return false;
}

type RowProps = {
    proposal: AssistantProposalView;
    grouped: boolean;
    /** Applied or left as a whole, by buttons that are not the row's. */
    settledBelow?: boolean;
    assignees: Assignee[];
    today: string;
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
    settledBelow = false,
    assignees,
    today,
    edits,
    onEditsChange,
    busy,
    onApply,
    onDiscard,
    onOpenCitation,
}: RowProps) {
    const t = useTranslations('assistant');
    const plainDate = usePlainDate();
    const tasks = useTranslations('tasks');
    const notes = useTranslations('notes');
    const statusName = (value: unknown) => (asString(value) ? tasks(asString(value)) : '');
    const [editing, setEditing] = useState(false);

    const Icon = kindIcon(proposal.kind);
    const merged = useMemo(() => effectivePayload(proposal, edits), [proposal, edits]);
    const before = proposal.before_snapshot;
    const isPending = proposal.status === 'pending';
    const isBlocked = hasUnresolvedBlocker(proposal, edits);
    const canEditFields =
        isPending && !proposal.hidden && proposal.kind !== 'complete_task' && proposal.kind !== 'reopen_task';

    const isTaskForm = ['create_task', 'update_task', 'create_subtask'].includes(proposal.kind);
    const isNoteForm = proposal.kind === 'draft_note' || proposal.kind === 'update_note';

    /** A change shows only what it changes; its editor starts from what the record holds. */
    const held = (field: string) => (field in merged ? merged[field] : before[field]);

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

    // A subtask is read on its parent's checklist, so the parent is what the card links to.
    const chipRef = proposal.kind === 'create_subtask' ? proposal.target : (proposal.result ?? proposal.target);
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
        // Cleared on the card: the name it came with no longer holds.
        return !pickedId && edits && 'owner_id' in edits ? '' : asString(merged.owner_name);
    })();

    const dateName = (value: unknown) => (asString(value) ? plainDate(asString(value)) : '');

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

    /** Text of any length, all of it within reach: what is applied must be readable first. */
    const renderText = (text: string, label?: string, proposed = false) => (
        <div
            className={cn(
                'rounded-lg border p-2.5',
                proposed ? 'border-accent/25 bg-accent/[0.05]' : 'border-border/50 bg-text/[0.02]',
            )}
        >
            {label && (
                <p className={cn('mb-1 text-[11px] font-medium', proposed ? 'text-accent' : 'text-text-faint')}>
                    {label}
                </p>
            )}
            <p
                className={cn(
                    // Ends in the middle of a line, so a longer text is seen to go on.
                    'max-h-[9.5lh] overflow-y-auto text-xs leading-relaxed whitespace-pre-wrap',
                    proposed ? 'text-text' : 'text-text-muted',
                )}
            >
                {text}
            </p>
        </div>
    );

    const renderSubtasks = (inEditor: boolean) => (
        <ProposalSubtasks
            rows={rowsOf<SubtaskRow>(merged.subtasks)}
            editing={inEditor}
            onChange={(rows) => updateField('subtasks', rows)}
        />
    );

    const renderTargets = (inEditor: boolean) => (
        <ProposalTargets
            rows={rowsOf<TargetRow>(merged.targets)}
            before={before}
            unit={merged.unit as React.ComponentProps<typeof ProposalTargets>['unit']}
            frequency={merged.frequency as React.ComponentProps<typeof ProposalTargets>['frequency']}
            editing={inEditor}
            onChange={(rows) => updateField('targets', rows)}
        />
    );

    const renderOwnerSelect = () => {
        const id = asString(held('owner_id'));
        const name = 'owner_id' in merged ? ownerDisplay : asString(before.owner_name);
        return (
            <Field label={isTaskForm ? tasks('owner') : t('proposalField_owner')}>
                {(control) => (
                    <OwnerSelect
                        id={control.id}
                        value={id}
                        people={assignees}
                        owner={
                            id
                                ? {
                                      id,
                                      name,
                                      full_name: name,
                                      color_hue: null,
                                      initials: null,
                                      deleted: false,
                                  }
                                : null
                        }
                        onChange={(owner) => updateField('owner_id', owner || null)}
                    />
                )}
            </Field>
        );
    };

    const renderInput = (field: string, inputMode?: 'decimal') => (
        <Field label={t(`proposalField_${field}`)}>
            {(control) => (
                <Input
                    {...control}
                    inputMode={inputMode}
                    value={asString(held(field))}
                    onChange={(e) => updateField(field, e.target.value)}
                />
            )}
        </Field>
    );

    const renderTextarea = (field: string, label = field) => (
        <Field label={t(`proposalField_${label}`)}>
            {(control) => (
                <Textarea
                    {...control}
                    value={asString(held(field))}
                    onChange={(e) => updateField(field, e.target.value)}
                />
            )}
        </Field>
    );

    const renderFields = () => {
        switch (proposal.kind) {
            case 'create_task':
            case 'create_subtask': {
                const title = asString(merged.title).trim();
                const due = asString(merged.due_date);
                const priority = asString(merged.priority);
                const committee = asString(merged.committee_name);
                const sourceNote = asString(merged.source_note_title);
                const desc = asString(merged.description);
                return (
                    <div className="space-y-1.5">
                        {renderSimpleLine(t('proposalField_title'), title, !title)}
                        {ownerDisplay && renderSimpleLine(t('proposalField_owner'), ownerDisplay)}
                        {due && renderSimpleLine(t('proposalField_dueDate'), dateName(due))}
                        {priority && renderSimpleLine(t('proposalField_priority'), t(`priority_${priority}`))}
                        {committee && renderSimpleLine(t('proposalField_committee'), committee)}
                        {sourceNote && renderSimpleLine(tasks('sourceNote'), sourceNote)}
                        {desc && renderSimpleLine(t('proposalField_description'), desc)}
                        {renderSubtasks(false)}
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
                            dateName(before.due_date),
                            dateName(merged.due_date),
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
                        renderDiffLine(t('proposalField_status'), statusName(before.status), statusName(merged.status)),
                    );
                }
                if ('committee_id' in merged) {
                    rows.push(
                        renderDiffLine(
                            t('proposalField_committee'),
                            asString(before.committee_name),
                            asString(merged.committee_name),
                        ),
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
                            statusName(before.status),
                            t('proposalStatusCompleted'),
                        )}
                        {Number(before.open_subtasks) > 0 && (
                            <p className="text-xs text-text-muted">
                                {t('proposalOpenSubtasks', { count: Number(before.open_subtasks) })}
                            </p>
                        )}
                    </div>
                );
            case 'reopen_task':
                return (
                    <div className="space-y-1.5">
                        {renderDiffLine(t('proposalField_status'), statusName(before.status), t('proposalStatusOpen'))}
                    </div>
                );
            case 'draft_note': {
                const title = asString(merged.title).trim();
                const date = asString(merged.note_date);
                const committee = asString(merged.committee_name);
                const type = asString(merged.note_type);
                const content = asString(merged.content);
                return (
                    <div className="space-y-1.5">
                        {renderSimpleLine(t('proposalField_title'), title, !title)}
                        {date && renderSimpleLine(t('proposalField_date'), dateName(date))}
                        {type && renderSimpleLine(notes('type'), notes(type))}
                        {committee && renderSimpleLine(t('proposalField_committee'), committee)}
                        {content && renderText(content)}
                    </div>
                );
            }
            case 'update_note': {
                const prevTitle = asString(before.title);
                const nextTitle = asString(merged.title);
                const prevContent = asString(before.content);
                const nextContent = 'content' in merged ? asString(merged.content) : prevContent;
                const kept = prevContent.trimEnd();
                // Added at the end, where a long note would hide it: only what is new is shown.
                const added = kept && nextContent.startsWith(kept) ? nextContent.slice(kept.length).trim() : '';
                return (
                    <div className="space-y-2">
                        {nextTitle &&
                            nextTitle !== prevTitle &&
                            renderDiffLine(t('proposalField_title'), prevTitle, nextTitle)}
                        {added
                            ? renderText(added, t('proposalAdded'), true)
                            : nextContent !== prevContent && (
                                  <div className="grid gap-1.5 sm:grid-cols-2">
                                      {renderText(prevContent || '—', t('proposalBefore'))}
                                      {renderText(nextContent || '—', t('proposalAfter'), true)}
                                  </div>
                              )}
                    </div>
                );
            }
            case 'add_kpi_reading': {
                const val = asString(merged.value).trim();
                const date = asString(merged.reading_date);
                const note = asString(merged.note);
                const replaced = proposal.warnings.find((warning) => warning.code === 'duplicate_reading_date');
                const moved = replaced !== undefined && replaced.source_text !== date;
                const existingVal = asString((!moved && before.existing_date_value) || before.current_value);
                return (
                    <div className="space-y-1.5">
                        {existingVal
                            ? renderDiffLine(t('proposalField_value'), existingVal, val || '—')
                            : renderSimpleLine(t('proposalField_value'), val, !val)}
                        {renderSimpleLine(t('proposalField_date'), dateName(date), !date)}
                        {note && renderSimpleLine(t('proposalField_note'), note)}
                    </div>
                );
            }
            case 'update_kpi_owner':
                return renderDiffLine(
                    t('proposalField_owner'),
                    asString(before.owner_name) || t('proposalNoOwner'),
                    ownerDisplay,
                );
            case 'set_kpi_targets':
                return renderTargets(false);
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
        <div className="mt-2.5 space-y-4 rounded-xl border border-border/60 bg-bg/50 p-4">
            {(isTaskForm || isNoteForm) && renderInput('title')}

            {isTaskForm && (
                <div className="grid gap-4 sm:grid-cols-3">
                    {renderOwnerSelect()}
                    <Field label={t('proposalField_dueDate')}>
                        {(control) => (
                            <DueDateField
                                id={control.id}
                                value={asString(held('due_date')) || null}
                                today={today}
                                onChange={(day) => updateField('due_date', day)}
                            />
                        )}
                    </Field>
                    <Field label={t('proposalField_priority')}>
                        {(control) => (
                            <PrioritySelect
                                id={control.id}
                                value={asString(held('priority')) as TaskPriority | ''}
                                onChange={(priority) => updateField('priority', priority || null)}
                            />
                        )}
                    </Field>
                </div>
            )}

            {isTaskForm && renderTextarea('description')}
            {isNoteForm && renderTextarea('content')}

            {renderSubtasks(true)}
            {proposal.kind === 'update_kpi_owner' && renderOwnerSelect()}
            {proposal.kind === 'set_kpi_targets' && renderTargets(true)}

            {proposal.kind === 'add_kpi_reading' && (
                <>
                    <div className="grid gap-4 sm:grid-cols-2">
                        {renderInput('value', 'decimal')}
                        <Field label={t('proposalField_date')}>
                            {(control) => (
                                <DatePicker
                                    id={control.id}
                                    label={t('proposalField_date')}
                                    value={asString(merged.reading_date) || null}
                                    today={today}
                                    onChange={(day) => updateField('reading_date', day)}
                                />
                            )}
                        </Field>
                    </div>
                    {renderInput('note')}
                </>
            )}

            {proposal.kind === 'add_comment' && renderTextarea('body', 'comment')}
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
            {proposal.hidden ? (
                <p className="text-xs text-text-muted">{t('peekUnavailable')}</p>
            ) : editing && canEditFields ? (
                renderInlineEditor()
            ) : (
                renderFields()
            )}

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
                                    <p className="font-medium text-status-warn-ink">
                                        {t(
                                            warning.candidates?.length
                                                ? 'proposalAmbiguousOwner'
                                                : 'proposalUnknownOwner',
                                        )}
                                    </p>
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
                                                            'cursor-pointer rounded-lg border px-2.5 py-1 text-xs font-medium transition-colors pointer-coarse:min-h-11',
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
                                    <span>{t('proposalResolvedDate', { date: dateName(warning.resolved_value) })}</span>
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

                        if (warning.code === 'resolved_period' && warning.source_text) {
                            return (
                                <div
                                    key={`period-${idx}`}
                                    className="flex items-center gap-2 rounded-lg bg-accent/[0.08] px-3 py-1.5 text-xs text-text-muted"
                                >
                                    <Calendar className="size-3.5 shrink-0 text-accent" aria-hidden={true} />
                                    <span>{t('proposalResolvedPeriod', { source: warning.source_text })}</span>
                                </div>
                            );
                        }

                        if (warning.code === 'too_long' && isTooLong(warning, merged)) {
                            const label = warning.field === 'body' ? 'comment' : warning.field;
                            return (
                                <p key={`long-${idx}`} className="text-xs font-medium text-danger">
                                    {t(`proposalField_${label}`)}:{' '}
                                    {t('proposalTooLong', { limit: Number(warning.resolved_value) })}
                                </p>
                            );
                        }

                        if (
                            warning.code === 'duplicate_reading_date' &&
                            warning.source_text === asString(merged.reading_date)
                        ) {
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
                        : proposal.error_code === 'not_found'
                          ? t('peekUnavailable')
                          : t('proposalValidationFailed')}
                </div>
            )}

            {proposal.status === 'undone' && <p className="text-xs text-text-muted">{t('proposalUndoneNotice')}</p>}

            {/* Action buttons */}
            {isPending && !settledBelow && (
                <div className="flex flex-wrap items-center gap-2 pt-0.5">
                    {!grouped && (
                        <Button
                            type="button"
                            size="sm"
                            disabled={isBlocked || busy}
                            onClick={onApply}
                            className="h-8 pointer-coarse:h-11 rounded-lg bg-[#2563EB] px-3.5 text-xs font-medium text-white hover:bg-[#1D4ED8] disabled:opacity-45"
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
                            className="h-8 pointer-coarse:h-11 rounded-lg px-3 text-xs"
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
                        className="h-8 pointer-coarse:h-11 rounded-lg px-3 text-xs text-text-muted hover:text-text"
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
    today,
    busyIds,
    busyAll = false,
    onApply,
    onDiscard,
    onApplyAll,
    onOpenCitation,
    onLater,
}: Props) {
    const t = useTranslations('assistant');
    const [editsById, setEditsById] = useState<Record<string, Record<string, unknown>>>({});

    if (proposals.length === 0) return null;

    const grouped = proposals.length > 1;
    const pendingItems = proposals.filter((p) => p.status === 'pending');
    // ASST-W07: the server marks a record that is gone and goes on with the rest.
    const anyPendingBlocked = pendingItems.some(
        (p) => !(grouped && p.hidden) && hasUnresolvedBlocker(p, editsById[p.id]),
    );

    const duringCall = onLater && pendingItems.length > 0 && (
        <div className="grid gap-3">
            <p className="text-xs text-text-muted">
                {t(anyPendingBlocked ? 'callNotReady' : needsTap(proposals) ? 'callTapOnly' : 'callSayYes')}
            </p>
            <div className="flex gap-2">
                <Button
                    type="button"
                    disabled={anyPendingBlocked || busyAll || pendingItems.some((p) => busyIds?.has(p.id))}
                    onClick={() =>
                        grouped ? onApplyAll(turnId, editsById) : onApply(proposals[0], editsById[proposals[0].id])
                    }
                    className="h-11 min-w-0 flex-1 rounded-xl bg-[#2563EB] text-sm font-medium text-white hover:bg-[#1D4ED8] disabled:opacity-45"
                >
                    <Check aria-hidden={true} />
                    {t(grouped ? 'proposalApplyAll' : 'proposalApply')}
                </Button>
                <Button
                    type="button"
                    variant="outline"
                    onClick={onLater}
                    className="h-11 min-w-0 flex-1 rounded-xl text-sm"
                >
                    {t('callLater')}
                </Button>
            </div>
        </div>
    );

    if (!grouped) {
        const proposal = proposals[0];
        const busy = Boolean(busyIds?.has(proposal.id));
        return (
            <div className="mt-3.5 rounded-2xl border border-border/75 bg-surface/75 p-4 shadow-xs">
                <ProposalRow
                    proposal={proposal}
                    grouped={false}
                    settledBelow={Boolean(onLater)}
                    assignees={assignees}
                    today={today}
                    edits={editsById[proposal.id]}
                    onEditsChange={(next) => setEditsById((prev) => ({ ...prev, [proposal.id]: next }))}
                    busy={busy}
                    onApply={() => onApply(proposal, editsById[proposal.id])}
                    onDiscard={() => onDiscard(proposal)}
                    onOpenCitation={onOpenCitation}
                />
                {duringCall && <div className="mt-3">{duringCall}</div>}
            </div>
        );
    }

    return (
        <div className="mt-3.5 overflow-hidden rounded-2xl border border-border/75 bg-surface/75 shadow-xs">
            <div className="flex items-center justify-between gap-3 border-b border-border/50 bg-text/[0.02] px-4 py-2.5">
                <span className="text-xs font-semibold text-text">
                    {pendingItems.length > 0
                        ? t('proposalGroupHeader', { count: pendingItems.length })
                        : t('proposalGroupDone')}
                </span>
                {pendingItems.length > 0 && !onLater && (
                    <Button
                        type="button"
                        size="sm"
                        disabled={anyPendingBlocked || busyAll}
                        onClick={() => onApplyAll(turnId, editsById)}
                        className="h-8 pointer-coarse:h-11 rounded-lg bg-[#2563EB] px-3.5 text-xs font-medium text-white hover:bg-[#1D4ED8] disabled:opacity-45"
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
                        settledBelow={Boolean(onLater)}
                        assignees={assignees}
                        today={today}
                        edits={editsById[proposal.id]}
                        onEditsChange={(next) => setEditsById((prev) => ({ ...prev, [proposal.id]: next }))}
                        busy={busyAll || Boolean(busyIds?.has(proposal.id))}
                        onApply={() => onApply(proposal, editsById[proposal.id])}
                        onDiscard={() => onDiscard(proposal)}
                        onOpenCitation={onOpenCitation}
                    />
                ))}
            </div>
            {duringCall && <div className="border-t border-border/50 p-4">{duringCall}</div>}
        </div>
    );
}
