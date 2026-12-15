import { Form, Link } from '@inertiajs/react';
import { Check, NotebookPen, Plus, Trash2 } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { useReturnTo } from '@/entity/adapter/useReturnTo';
import { ChoiceSelect } from '@/components/ChoiceSelect';
import { DatePicker } from '@/components/DatePicker';
import { Dialog, DialogContent, DialogTitle } from '@/components/Dialog';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { RecordSection } from '@/components/RecordSection';
import { Textarea } from '@/components/Textarea';
import { useNotice } from '@/components/Toast';
import { markListStale, recordFormOptions } from '@/entity/adapter/stale-list';
import { SaveError, useAction } from '@/entity/adapter/useAction';
import { cn } from '@/lib/cn';
import { useCount, usePlainDate } from '@/lib/format';

import { decisionStatuses, type CommitteeDecision, type CommitteeRecord, type DecisionStatus } from './types';

type Props = {
    committee: CommitteeRecord;
    today: string;
    readOnly: boolean;
    canAddTask: boolean;
};

const statusKey: Record<DecisionStatus, string> = {
    pending_implementation: 'decisionPending',
    implemented: 'decisionImplemented',
    deferred: 'decisionDeferred',
    superseded: 'decisionSuperseded',
};

const statusTone: Record<DecisionStatus, string> = {
    pending_implementation: 'bg-amber-500/15 text-amber-700 dark:text-amber-300',
    implemented: 'bg-success/15 text-success',
    deferred: 'bg-text/[0.06] text-text-muted',
    superseded: 'bg-text/[0.06] text-text-muted line-through',
};

export function CommitteeDecisions({ committee, today, readOnly, canAddTask }: Props) {
    const t = useTranslations('committees');
    const common = useTranslations('common');
    const act = useAction('committees');
    const notice = useNotice();
    const count = useCount();
    const decisions = committee.decisions ?? [];
    const [filter, setFilter] = useState<'all' | DecisionStatus>('all');
    const [dialogOpen, setDialogOpen] = useState(false);

    const visible = useMemo(
        () => (filter === 'all' ? decisions : decisions.filter((decision) => decision.status === filter)),
        [decisions, filter],
    );

    const filterItems = useMemo(
        () => [
            { value: 'all' as const, text: t('allDecisions'), label: t('allDecisions') },
            ...decisionStatuses.map((value) => ({ value, text: t(statusKey[value]), label: t(statusKey[value]) })),
        ],
        [t],
    );

    const updateDecision = async (decision: CommitteeDecision, patch: Record<string, unknown>) => {
        try {
            await act('patch', `/committees/${committee.id}/decisions/${decision.id}`, {
                revision: decision.revision,
                ...patch,
            });
            return true;
        } catch (error) {
            if (error instanceof SaveError && error.fields.reference_code === 'duplicate') {
                notice(t('duplicateDecisionCode'));
            } else {
                notice(common('error'));
            }
            return false;
        }
    };

    const removeDecision = async (decision: CommitteeDecision) => {
        try {
            await act('delete', `/committees/${committee.id}/decisions/${decision.id}`);
        } catch {
            notice(common('error'));
        }
    };

    return (
        <RecordSection
            ruled={true}
            title={t('decisions')}
            aside={
                <>
                    {decisions.length > 0 && (
                        <span className="rounded-md bg-text/8 px-1.5 py-px text-[0.6875rem] font-medium tabular-nums">
                            {count(decisions.length)}
                        </span>
                    )}
                    <span className="ms-auto flex items-center gap-1.5">
                        {decisions.length > 1 && (
                            <ChoiceSelect
                                label={t('decisionStatus')}
                                value={filter}
                                items={filterItems}
                                onChange={setFilter}
                                size="sm"
                            />
                        )}
                        {!readOnly && (
                            <button
                                type="button"
                                onClick={() => setDialogOpen(true)}
                                className="press inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-xs font-normal text-text-muted outline-none transition-colors hover:bg-text/8 hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50"
                            >
                                <Plus aria-hidden={true} className="size-3.5" />
                                {t('logDecision')}
                            </button>
                        )}
                    </span>
                </>
            }
        >
            {visible.length === 0 ? (
                <p className="px-2 text-sm text-text-muted">{t('noDecisions')}</p>
            ) : (
                <ul className="grid min-w-0 divide-y divide-text/[0.06] overflow-hidden rounded-2xl bg-text/[0.03] ring-1 ring-text/[0.08]">
                    {visible.map((decision) => (
                        <DecisionRow
                            key={decision.id}
                            decision={decision}
                            from={committee.name}
                            readOnly={readOnly}
                            canAddTask={canAddTask}
                            onUpdate={(patch) => updateDecision(decision, patch)}
                            onRemove={() => removeDecision(decision)}
                            committeeId={committee.id}
                        />
                    ))}
                </ul>
            )}
            <Dialog open={dialogOpen} onOpenChange={setDialogOpen}>
                <DialogContent closeLabel={common('close')}>
                    <DialogTitle>{t('logDecision')}</DialogTitle>
                    {dialogOpen && (
                        <LogDecisionForm committee={committee} today={today} onClose={() => setDialogOpen(false)} />
                    )}
                </DialogContent>
            </Dialog>
        </RecordSection>
    );
}

function LogDecisionForm({
    committee,
    today,
    onClose,
}: {
    committee: CommitteeRecord;
    today: string;
    onClose: () => void;
}) {
    const t = useTranslations('committees');
    const common = useTranslations('common');
    const [referenceCode, setReferenceCode] = useState(committee.next_decision_code ?? '');
    const [decisionDate, setDecisionDate] = useState<string | null>(today);
    const [title, setTitle] = useState('');
    const [rationale, setRationale] = useState('');
    const [status, setStatus] = useState<DecisionStatus>('pending_implementation');
    const [sourceNoteId, setSourceNoteId] = useState('');
    const statusItems = useMemo(
        () => decisionStatuses.map((value) => ({ value, text: t(statusKey[value]), label: t(statusKey[value]) })),
        [t],
    );
    const noteItems = useMemo(
        () => [
            { value: '', text: t('noSourceNote'), label: <span className="text-text-muted">{t('noSourceNote')}</span> },
            ...committee.notes.map((note) => ({ value: note.id, text: note.title, label: note.title })),
        ],
        [committee.notes, t],
    );

    return (
        <Form
            action={`/committees/${committee.id}/decisions`}
            method="post"
            className="grid gap-4"
            options={recordFormOptions('committees')}
            onBefore={() => Boolean(title.trim())}
            onSuccess={() => {
                markListStale();
                onClose();
            }}
        >
            {({ errors, processing }) => (
                <>
                    <div className="grid grid-cols-2 gap-3">
                        <Field
                            label={t('decisionCode')}
                            error={errors.reference_code === 'duplicate' ? t('duplicateDecisionCode') : undefined}
                        >
                            {(control) => (
                                <Input
                                    name="reference_code"
                                    maxLength={64}
                                    {...control}
                                    dir="ltr"
                                    value={referenceCode}
                                    onChange={(event) => setReferenceCode(event.target.value)}
                                    placeholder="RES-2026-01"
                                />
                            )}
                        </Field>
                        <Field label={t('decisionDate')}>
                            {(control) => (
                                <DatePicker
                                    name="decision_date"
                                    id={control.id}
                                    label={t('decisionDate')}
                                    value={decisionDate}
                                    onChange={setDecisionDate}
                                    today={today}
                                />
                            )}
                        </Field>
                    </div>
                    <Field label={t('decisionStatement')}>
                        {(control) => (
                            <Input
                                name="title"
                                maxLength={500}
                                {...control}
                                dir="auto"
                                value={title}
                                onChange={(event) => setTitle(event.target.value)}
                                placeholder={t('decisionStatementPlaceholder')}
                                required
                            />
                        )}
                    </Field>
                    <Field label={t('decisionRationale')}>
                        {(control) => (
                            <Textarea
                                name="rationale"
                                maxLength={50000}
                                {...control}
                                dir="auto"
                                rows={3}
                                value={rationale}
                                onChange={(event) => setRationale(event.target.value)}
                                placeholder={t('decisionRationalePlaceholder')}
                            />
                        )}
                    </Field>
                    <div className="grid grid-cols-2 gap-3">
                        <Field label={t('decisionStatus')}>
                            {(control) => (
                                <ChoiceSelect
                                    name="status"
                                    id={control.id}
                                    label={t('decisionStatus')}
                                    value={status}
                                    items={statusItems}
                                    onChange={setStatus}
                                />
                            )}
                        </Field>
                        {committee.notes.length > 0 && (
                            <Field label={t('sourceNote')}>
                                {(control) => (
                                    <ChoiceSelect
                                        name="source_note_id"
                                        id={control.id}
                                        label={t('sourceNote')}
                                        value={sourceNoteId}
                                        items={noteItems}
                                        onChange={setSourceNoteId}
                                    />
                                )}
                            </Field>
                        )}
                    </div>
                    {Object.keys(errors).length > 0 && errors.reference_code !== 'duplicate' && (
                        <p role="alert" className="text-xs text-danger">
                            {common('error')}
                        </p>
                    )}
                    <div className="flex justify-end gap-2">
                        <Button type="button" variant="ghost" onClick={onClose}>
                            {common('cancel')}
                        </Button>
                        <Button type="submit" disabled={!title.trim() || processing}>
                            {processing ? common('saving') : t('logDecision')}
                        </Button>
                    </div>
                </>
            )}
        </Form>
    );
}

function DecisionRow({
    decision,
    from,
    readOnly,
    canAddTask,
    onUpdate,
    onRemove,
    committeeId,
}: {
    decision: CommitteeDecision;
    /** EP-B57: the committee's name, which its source note's panel offers to go back to. */
    from: string;
    readOnly: boolean;
    canAddTask: boolean;
    onUpdate: (patch: Record<string, unknown>) => Promise<boolean>;
    onRemove: () => Promise<void>;
    committeeId: string;
}) {
    const t = useTranslations('committees');
    const common = useTranslations('common');
    const date = usePlainDate();
    const returnTo = useReturnTo(from);
    const [addingTask, setAddingTask] = useState(false);
    const [taskTitle, setTaskTitle] = useState('');

    const statusItems = useMemo(
        () => decisionStatuses.map((value) => ({ value, text: t(statusKey[value]), label: t(statusKey[value]) })),
        [t],
    );

    const anchor = `decision-${decision.id}`;
    useEffect(() => {
        if (window.location.hash !== '#' + anchor) return;
        const frame = requestAnimationFrame(() => {
            const row = document.getElementById(anchor);
            row?.focus({ preventScroll: true });
            row?.scrollIntoView({ block: 'center' });
        });
        return () => cancelAnimationFrame(frame);
    }, [anchor]);

    const allTasksDone =
        decision.tasks_total > 0 &&
        decision.tasks_completed === decision.tasks_total &&
        decision.status === 'pending_implementation';

    return (
        <li
            id={anchor}
            tabIndex={-1}
            className="grid min-w-0 gap-2 px-3.5 py-3 text-sm scroll-mt-24 focus:bg-accent-soft focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent"
        >
            <div className="flex min-w-0 flex-wrap items-center gap-2">
                <span
                    dir="ltr"
                    className="rounded-md bg-text/[0.07] px-1.5 py-0.5 font-mono text-[0.6875rem] font-semibold text-text"
                >
                    {decision.reference_code}
                </span>
                <time dateTime={decision.decision_date} className="text-xs text-text-muted tabular-nums">
                    {date(decision.decision_date)}
                </time>
                <div className="ms-auto flex shrink-0 items-center gap-1.5">
                    {readOnly ? (
                        <span
                            className={cn(
                                'rounded-full px-2 py-0.5 text-[0.6875rem] font-medium',
                                statusTone[decision.status],
                            )}
                        >
                            {t(statusKey[decision.status])}
                        </span>
                    ) : (
                        <ChoiceSelect
                            label={t('decisionStatus')}
                            value={decision.status}
                            items={statusItems}
                            onChange={(status) => onUpdate({ status })}
                            size="sm"
                        />
                    )}
                    {!readOnly && (
                        <button
                            type="button"
                            aria-label={t('removeDecision', { code: decision.reference_code })}
                            title={t('removeDecision', { code: decision.reference_code })}
                            onClick={onRemove}
                            className="press inline-flex size-7 items-center justify-center rounded-full text-text-muted outline-none transition-colors hover:bg-danger/10 hover:text-danger focus-visible:ring-3 focus-visible:ring-ring/50"
                        >
                            <Trash2 className="size-3.5" aria-hidden={true} />
                        </button>
                    )}
                </div>
            </div>
            <p
                dir="auto"
                className={cn(
                    'text-[0.8125rem] font-medium',
                    decision.status === 'superseded' && 'text-text-muted line-through',
                )}
            >
                {decision.title}
            </p>
            {decision.rationale && (
                <p dir="auto" className="text-xs whitespace-pre-wrap text-text-muted">
                    {decision.rationale}
                </p>
            )}
            <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-text-muted">
                {decision.source_note && (
                    <Link
                        href={returnTo(`/notes?panel=${decision.source_note.id}`)}
                        className="inline-flex min-w-0 items-center gap-1 rounded-full outline-none transition-colors hover:text-accent focus-visible:ring-3 focus-visible:ring-ring/50"
                    >
                        <NotebookPen className="size-3 shrink-0" aria-hidden={true} />
                        <bdi className="truncate">{decision.source_note.title}</bdi>
                    </Link>
                )}
                {decision.tasks_total > 0 && (
                    <span className="tabular-nums">
                        {t('decisionTasksProgress', {
                            done: decision.tasks_completed,
                            total: decision.tasks_total,
                        })}
                    </span>
                )}
                {allTasksDone && !readOnly && (
                    <button
                        type="button"
                        onClick={() => onUpdate({ status: 'implemented' })}
                        className="press inline-flex items-center gap-1 rounded-full bg-success/12 px-2 py-0.5 text-[0.6875rem] font-medium text-success transition-colors hover:bg-success/20"
                    >
                        <Check className="size-3" aria-hidden={true} />
                        {t('markImplemented')}
                    </button>
                )}
                {canAddTask && !addingTask && (
                    <button
                        type="button"
                        onClick={() => setAddingTask(true)}
                        className="press inline-flex items-center gap-1 rounded-full px-1.5 py-0.5 text-text-muted transition-colors hover:bg-text/8 hover:text-text"
                    >
                        <Plus className="size-3" aria-hidden={true} />
                        {t('addFollowUpTask')}
                    </button>
                )}
            </div>
            {addingTask && (
                <Form
                    action={`/committees/${committeeId}/decisions/${decision.id}/tasks`}
                    method="post"
                    className="mt-1 flex items-center gap-2"
                    options={recordFormOptions('committees')}
                    onBefore={() => Boolean(taskTitle.trim())}
                    onSuccess={() => {
                        markListStale();
                        setTaskTitle('');
                        setAddingTask(false);
                    }}
                >
                    {({ errors, processing }) => (
                        <>
                            <Input
                                name="title"
                                maxLength={500}
                                aria-label={t('addFollowUpTask')}
                                dir="auto"
                                value={taskTitle}
                                onChange={(event) => setTaskTitle(event.target.value)}
                                placeholder={t('followUpTaskPlaceholder')}
                                className="h-8 text-xs"
                                autoFocus
                            />
                            {Object.keys(errors).length > 0 && (
                                <span role="alert" className="text-xs text-danger">
                                    {common('error')}
                                </span>
                            )}
                            <Button type="submit" size="sm" disabled={!taskTitle.trim() || processing}>
                                {processing ? common('saving') : common('add')}
                            </Button>
                            <Button
                                type="button"
                                size="sm"
                                variant="ghost"
                                onClick={() => {
                                    setAddingTask(false);
                                    setTaskTitle('');
                                }}
                            >
                                {common('cancel')}
                            </Button>
                        </>
                    )}
                </Form>
            )}
        </li>
    );
}
