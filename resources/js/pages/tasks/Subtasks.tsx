import {
    ArrowDown,
    ArrowUp,
    CalendarDays,
    Check,
    CornerLeftUp,
    Ellipsis,
    Eye,
    GripVertical,
    Plus,
    Trash2,
    UserRound,
} from 'lucide-react';
import { useId, useState } from 'react';
import { useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import { Button } from '@/components/Button';
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/Dialog';
import { FoldMore } from '@/components/FoldMore';
import { Input } from '@/components/Input';
import { Menu, MenuContent, MenuItem, MenuTrigger } from '@/components/Menu';
import { RecordSection } from '@/components/RecordSection';
import { useNotice, useUndoToast } from '@/components/Toast';
import { SaveError, useAction } from '@/entity/adapter/useAction';
import { useDragOrder } from '@/entity/core/use-drag-order';
import { cn } from '@/lib/cn';

import { useDueLabel } from './due-label';
import { DueDateField, OwnerSelect, TaskProperty } from './TaskPickers';
import { TaskToggle } from './TaskToggle';
import type { Assignee, Subtask, TaskPatch, TaskRecord } from './types';

const duePill = {
    danger: 'bg-danger/12 text-danger',
    accent: 'bg-accent/14 text-accent',
    muted: 'bg-text/[0.06] text-text-muted',
};

// TASKS-B08: the record's checklist. Each line is a task of its own, so its toggle, its title, its
// place, "Make a task" and the trash each write that one subtask, and the record is asked for
// again. A line is dragged to a new place by its grip; the menu's "Move up" and "Move down" do the
// same by keyboard or one press, so dragging is never the only way. Open lines are all shown;
// of the completed ones the first shows, and the rest open on a press. A subtask can be given to a
// person and a day (TASKS-B10): the eye on an open line opens those two facts, and the line shows them.
export function Subtasks({ task, today, people }: { task: TaskRecord; today: string; people: Assignee[] }) {
    const t = useTranslations('tasks');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    const act = useAction('tasks');
    const offerUndo = useUndoToast();
    const notice = useNotice();
    const [pending, setPending] = useState(false);
    const [showDone, setShowDone] = useState(false);
    const [detailsOf, setDetailsOf] = useState<string | null>(null);
    const dueLabel = useDueLabel(today);
    const subtasks = task.subtasks;
    const open = subtasks.filter((subtask) => subtask.status !== 'completed');
    const completed = subtasks.filter((subtask) => subtask.status === 'completed');
    // One or two completed lines are simply shown; more than that fold behind "Show more".
    const folds = completed.length > 2;
    const readOnly = task.deleted_at !== null;
    const lockedParent = readOnly || Boolean(task.subtask_only);

    // One write at a time: each names a revision or an order the one before it may have moved.
    async function run(write: () => Promise<void>) {
        setPending(true);

        try {
            await write();
        } catch (error) {
            notice(error instanceof SaveError && error.fields.revision ? errors('conflict') : common('error'));
        } finally {
            setPending(false);
        }
    }

    // The whole order with the open lines in a new sequence: a completed line keeps its slot.
    const saveOrder = (ids: string[]) => {
        const next = [...ids];

        return run(() =>
            act('put', `/tasks/${task.id}/subtask-order`, {
                ids: subtasks.map((subtask) =>
                    subtask.status === 'completed' ? subtask.id : (next.shift() ?? subtask.id),
                ),
            }),
        );
    };

    const move = (index: number, by: -1 | 1) => {
        const ids = open.map((subtask) => subtask.id);
        const [moved] = ids.splice(index, 1);

        return moved ? saveOrder([...ids.slice(0, index + by), moved, ...ids.slice(index + by)]) : undefined;
    };

    const convert = (subtask: Subtask) =>
        run(() => act('post', `/tasks/${subtask.id}/promotion`, { revision: subtask.revision }));

    const trash = (subtask: Subtask) =>
        run(async () => {
            const op = crypto.randomUUID();

            await act('delete', `/tasks/${subtask.id}`, { revision: subtask.revision, op });
            offerUndo({
                message: t('subtaskDeletedToast'),
                labels: { undo: common('undo'), failed: common('undoFailed') },
                undo: () => act('delete', `/tasks/deletions/${op}`),
            });
        });

    const drag = useDragOrder(
        open.map((subtask) => subtask.id),
        saveOrder,
    );
    // The open lines in the order shown: the saved order, or the one being dragged into.
    const lines = drag.order.flatMap((id) => open.find((subtask) => subtask.id === id) ?? []);

    if (readOnly && subtasks.length === 0) {
        return null;
    }

    const draggable = !lockedParent && open.length > 1;

    // `place` is the line's place among the open lines; a completed line has none and is not moved.
    const line = (subtask: Subtask, place: number | null) => {
        const canEdit = !lockedParent && subtask.can_edit !== false;
        const canDelete = !lockedParent && subtask.can_delete !== false;
        const canReorder = !lockedParent && place !== null;
        const hasMenu = canReorder || canEdit || canDelete;

        return (
            <li
                key={subtask.id}
                ref={place === null ? undefined : drag.row(subtask.id)}
                style={place === null ? undefined : drag.style(subtask.id)}
                className={cn(
                    'group/subtask flex max-sm:flex-wrap min-h-10 min-w-0 items-center gap-1 px-1.5 py-1 transition-colors hover:bg-text/[0.04]',
                    drag.dragging === subtask.id &&
                        'relative z-10 rounded-xl bg-surface-raised shadow-lg ring-1 ring-border',
                )}
            >
                {draggable && (
                    // Drag handle leads the row on hover; on touch the menu's Move up/down takes over.
                    <span
                        aria-hidden={true}
                        title={place !== null ? common('dragToReorder') : undefined}
                        className={cn(
                            'flex w-5 shrink-0 items-center justify-center text-text-muted/60 transition-opacity pointer-coarse:hidden',
                            place !== null
                                ? 'cursor-grab touch-none opacity-0 group-focus-within/subtask:opacity-100 group-hover/subtask:opacity-100 hover:text-text active:cursor-grabbing'
                                : 'pointer-events-none opacity-0',
                        )}
                        {...(place !== null ? drag.grip(subtask.id) : {})}
                    >
                        <GripVertical className="size-3.5" />
                    </span>
                )}
                {!readOnly && <TaskToggle task={subtask} subtask={true} />}
                <SubtaskTitle
                    subtask={subtask}
                    readOnly={!canEdit}
                    save={(title) =>
                        run(() => act('patch', `/tasks/${subtask.id}`, { revision: subtask.revision, title }))
                    }
                />
                {hasMenu && (
                    <span className="flex shrink-0 items-center opacity-0 transition-opacity group-focus-within/subtask:opacity-100 group-hover/subtask:opacity-100 has-[[data-popup-open]]:opacity-100 pointer-coarse:opacity-100">
                        <Menu>
                            <MenuTrigger
                                render={
                                    <Button
                                        variant="ghost"
                                        size="icon-sm"
                                        className="size-7 rounded-full text-text-muted hover:text-text pointer-coarse:size-10"
                                        aria-label={common('actionsFor', { name: subtask.title })}
                                    />
                                }
                            >
                                <Ellipsis className="size-3.5" />
                            </MenuTrigger>
                            <MenuContent>
                                {canReorder && (
                                    <>
                                        <MenuItem
                                            disabled={pending || place === 0}
                                            onClick={() => void move(place, -1)}
                                        >
                                            <ArrowUp aria-hidden={true} />
                                            {common('moveUp')}
                                        </MenuItem>
                                        <MenuItem
                                            disabled={pending || place === open.length - 1}
                                            onClick={() => void move(place, 1)}
                                        >
                                            <ArrowDown aria-hidden={true} />
                                            {common('moveDown')}
                                        </MenuItem>
                                    </>
                                )}
                                {canEdit && (
                                    <MenuItem disabled={pending} onClick={() => void convert(subtask)}>
                                        <CornerLeftUp className="rtl:-scale-x-100" aria-hidden={true} />
                                        {t('convert')}
                                    </MenuItem>
                                )}
                                {canDelete && (
                                    <MenuItem tone="danger" disabled={pending} onClick={() => void trash(subtask)}>
                                        <Trash2 aria-hidden={true} />
                                        {common('delete')}
                                    </MenuItem>
                                )}
                            </MenuContent>
                        </Menu>
                    </span>
                )}
                {place !== null && <SubtaskFacts subtask={subtask} due={dueLabel(subtask)} />}
                {canEdit && place !== null && (
                    <Button
                        variant="ghost"
                        size="icon-sm"
                        className="size-7 shrink-0 rounded-full text-text-muted opacity-0 transition-opacity group-focus-within/subtask:opacity-100 group-hover/subtask:opacity-100 hover:text-text focus-visible:opacity-100 pointer-coarse:size-10 pointer-coarse:opacity-100"
                        aria-label={`${t('subtaskDetails')}: ${subtask.title}`}
                        onClick={() => setDetailsOf(subtask.id)}
                    >
                        <Eye className="size-3.5" />
                    </Button>
                )}
            </li>
        );
    };
    // Read from the checklist each time, so the dialog shows what was saved and leaves with its line.
    const detailed = open.find((subtask) => subtask.id === detailsOf);

    return (
        <RecordSection
            title={t('subtasks')}
            aside={
                subtasks.length > 0 && (
                    <span
                        className="ms-auto flex items-center gap-2.5 font-normal tabular-nums"
                        title={t('progress', { done: completed.length, total: subtasks.length })}
                    >
                        <progress
                            aria-label={t('progress', { done: completed.length, total: subtasks.length })}
                            className={cn(
                                'h-1.5 w-20 rounded-full sm:w-24',
                                completed.length === subtasks.length ? 'text-success' : 'text-accent',
                            )}
                            value={completed.length}
                            max={subtasks.length}
                        />
                        <span
                            className={cn(
                                'text-xs font-medium',
                                completed.length === subtasks.length ? 'text-success' : 'text-text-muted',
                            )}
                        >
                            {t('progressShort', { done: completed.length, total: subtasks.length })}
                        </span>
                    </span>
                )
            }
        >
            <div className="task-checklist grid min-w-0 divide-y divide-border overflow-hidden rounded-2xl border bg-surface">
                {lines.length > 0 && (
                    <ul className="record-lines grid min-w-0 divide-y divide-text/[0.06]">
                        {lines.map((subtask) => line(subtask, open.indexOf(subtask)))}
                    </ul>
                )}
                {!lockedParent && (
                    <AddSubtask
                        label={t('subtaskTitle')}
                        placeholder={t('addSubtask')}
                        indent={draggable}
                        add={(title) => run(() => act('post', '/tasks', { title, parent_id: task.id }))}
                    />
                )}
                {/* What is left is the work. Of what is done the first line shows; the next is only a
                    picture of itself, inside the button that opens the rest (FoldMore). */}
                {completed.length > 0 && (
                    <div className="grid min-w-0 bg-text/[0.015]">
                        <ul className="record-lines grid min-w-0 divide-y divide-text/[0.05]">
                            {(showDone || !folds ? completed : completed.slice(0, 1)).map((subtask) =>
                                line(subtask, null),
                            )}
                        </ul>
                        {folds && (
                            <FoldMore
                                open={showDone}
                                toggle={() => setShowDone(!showDone)}
                                peek={
                                    <span className="flex min-h-9 min-w-0 items-center px-1.5">
                                        <span className="flex w-11 shrink-0 justify-center">
                                            <span className="flex size-4 items-center justify-center rounded-full bg-success text-background">
                                                <Check className="size-3 translate-y-[0.25px]" strokeWidth={2.5} />
                                            </span>
                                        </span>
                                        <bdi className="min-w-0 flex-1 truncate px-2 text-sm text-success line-through">
                                            {completed[1]?.title}
                                        </bdi>
                                    </span>
                                }
                            />
                        )}
                    </div>
                )}
            </div>
            {detailed && (
                <SubtaskDetails
                    subtask={detailed}
                    today={today}
                    people={people}
                    pending={pending}
                    save={(patch) =>
                        run(() => act('patch', `/tasks/${detailed.id}`, { revision: detailed.revision, ...patch }))
                    }
                    // The dialog is done with a line it sends away: an Undo brings the line back, not the dialog.
                    convert={() => {
                        setDetailsOf(null);
                        void convert(detailed);
                    }}
                    trash={() => {
                        setDetailsOf(null);
                        void trash(detailed);
                    }}
                    close={() => setDetailsOf(null)}
                />
            )}
            {task.deleted_subtasks.length > 0 && (
                <ul className="grid min-w-0 text-text-muted">
                    {task.deleted_subtasks.map((subtask) => (
                        <li key={subtask.id} className="flex min-h-9 min-w-0 items-center gap-2 text-sm">
                            <Trash2 className="size-3.5 shrink-0" aria-hidden={true} />
                            <bdi className="min-w-0 flex-1 truncate line-through">{subtask.title}</bdi>
                            <Button
                                size="sm"
                                variant="ghost"
                                disabled={pending}
                                aria-label={`${common('restore')}: ${subtask.title}`}
                                onClick={() =>
                                    void run(() =>
                                        act('post', `/tasks/${subtask.id}/restoration`, {
                                            revision: subtask.revision,
                                            op: subtask.deleted_op_id,
                                        }),
                                    )
                                }
                            >
                                {common('restore')}
                            </Button>
                        </li>
                    ))}
                </ul>
            )}
        </RecordSection>
    );
}

// What the line says of itself at rest: when it is due and whose it is.
function SubtaskFacts({ subtask, due }: { subtask: Subtask; due: ReturnType<ReturnType<typeof useDueLabel>> }) {
    if (!due && !subtask.owner) {
        return null;
    }

    return (
        <span className="flex shrink-0 items-center gap-1.5 pe-1 max-sm:order-last max-sm:basis-full max-sm:ps-12 max-sm:pb-1">
            {due && (
                <span
                    title={due.absolute}
                    className={cn('rounded-full px-2 py-0.5 text-[0.6875rem] font-medium', duePill[due.tone])}
                >
                    {due.label}
                </span>
            )}
            {subtask.owner && (
                <span title={subtask.owner.name} className="shrink-0">
                    <Avatar
                        name={subtask.owner.full_name}
                        hue={subtask.owner.color_hue}
                        letters={subtask.owner.initials}
                        size="xs"
                    />
                    <span className="sr-only">{subtask.owner.name}</span>
                </span>
            )}
        </span>
    );
}

type DetailsProps = {
    subtask: Subtask;
    today: string;
    people: Assignee[];
    pending: boolean;
    save: (patch: Pick<TaskPatch, 'owner_id' | 'due_date'>) => Promise<void>;
    convert: () => void;
    trash: () => void;
    close: () => void;
};

function SubtaskDetails({ subtask, today, people, pending, save, convert, trash, close }: DetailsProps) {
    const fields = useId();
    const t = useTranslations('tasks');
    const common = useTranslations('common');

    return (
        <Dialog open={true} onOpenChange={(open) => !open && close()}>
            <DialogContent
                sheet={true}
                closeLabel={common('close')}
                className="task-dialog @container gap-4 p-5 lg:max-w-lg lg:p-6"
            >
                <div className="grid gap-1.5">
                    <DialogTitle className="text-lg break-words">
                        <bdi>{subtask.title}</bdi>
                    </DialogTitle>
                    <DialogDescription className="sr-only">{t('subtaskDetailsDescription')}</DialogDescription>
                </div>
                <fieldset
                    disabled={pending}
                    className="task-fields grid min-w-0 gap-0.5 border-y border-border/70 py-2"
                >
                    <TaskProperty icon={UserRound} label={t('owner')} id={fields + '-owner'}>
                        <OwnerSelect
                            id={fields + '-owner'}
                            value={subtask.owner?.id ?? ''}
                            owner={subtask.owner}
                            people={people}
                            onChange={(owner) => void save({ owner_id: owner || null })}
                        />
                    </TaskProperty>
                    <TaskProperty icon={CalendarDays} label={t('dueDate')} id={fields + '-dueDate'}>
                        <DueDateField
                            id={fields + '-dueDate'}
                            value={subtask.due_date}
                            today={today}
                            onChange={(due_date) => void save({ due_date })}
                        />
                    </TaskProperty>
                </fieldset>
                {/* The × closes the dialog; the foot holds only what acts on the subtask, the trash apart at the far end. */}
                <div className="flex flex-wrap items-center justify-between gap-2 max-sm:[&>button]:w-full">
                    <Button
                        variant="ghost"
                        className="bg-accent-soft text-accent hover:bg-accent/20 hover:text-accent"
                        disabled={pending}
                        onClick={convert}
                    >
                        <CornerLeftUp className="rtl:-scale-x-100" aria-hidden={true} />
                        {t('convert')}
                    </Button>
                    <Button
                        variant="ghost"
                        className="text-danger hover:bg-danger/10 hover:text-danger"
                        disabled={pending}
                        onClick={trash}
                    >
                        <Trash2 aria-hidden={true} />
                        {common('delete')}
                    </Button>
                </div>
            </DialogContent>
        </Dialog>
    );
}

type TitleProps = { subtask: Subtask; readOnly: boolean; save: (title: string) => Promise<void> };

// Saves on leave, as the record's own title does. A completed line is read, not edited.
function SubtaskTitle({ subtask, readOnly, save }: TitleProps) {
    const t = useTranslations('tasks');
    const completed = subtask.status === 'completed';

    if (readOnly || completed) {
        return (
            <bdi className={cn('min-w-0 flex-1 truncate px-2 text-sm', completed && 'text-success line-through')}>
                {subtask.title}
            </bdi>
        );
    }

    return (
        <Input
            // The saved title is the draft's base: a save from elsewhere replaces it.
            key={subtask.title}
            defaultValue={subtask.title}
            maxLength={500}
            aria-label={`${t('subtaskTitle')}: ${subtask.title}`}
            className="plaintext h-8 min-w-0 flex-1 border-transparent bg-transparent px-2 dark:bg-transparent"
            onKeyDown={(event) => event.key === 'Enter' && event.currentTarget.blur()}
            onBlur={(event) => {
                const next = event.target.value.trim();

                if (next === '') {
                    event.target.value = subtask.title;
                } else if (next !== subtask.title) {
                    void save(next);
                }
            }}
        />
    );
}

type AddProps = {
    label: string;
    placeholder: string | undefined;
    indent: boolean;
    add: (title: string) => Promise<void>;
};

// Enter adds the line and keeps the field, so a checklist is typed one line after another. It is
// a write on the open record like the lines above it, not a form that is filled in and then sent.
function AddSubtask({ label, placeholder, indent, add }: AddProps) {
    const [title, setTitle] = useState('');

    // The checklist's next line, already there: a quiet plus and a place to type. Enter adds it
    // and keeps the caret, so several are typed in a row.
    return (
        <div className="record-line-new flex min-h-10 min-w-0 items-center gap-1 px-1.5 py-1 transition-colors hover:bg-text/[0.04]">
            {indent && <span aria-hidden={true} className="w-5 shrink-0 pointer-coarse:hidden" />}
            <span aria-hidden={true} className="flex w-11 shrink-0 justify-center text-text-muted/65">
                <Plus className="size-4" />
            </span>
            <Input
                value={title}
                maxLength={500}
                enterKeyHint="enter"
                aria-label={label}
                placeholder={placeholder}
                className="plaintext h-8 min-w-0 flex-1 border-transparent bg-transparent px-2 text-[0.8125rem] placeholder:text-text-muted/50 dark:bg-transparent"
                onChange={(event) => setTitle(event.target.value)}
                onKeyDown={(event) => {
                    const next = title.trim();

                    if (event.key === 'Enter' && !event.nativeEvent.isComposing && next !== '') {
                        setTitle('');
                        void add(next);
                    }
                }}
            />
        </div>
    );
}
