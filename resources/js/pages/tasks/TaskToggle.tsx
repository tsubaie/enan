import { Check, RotateCcw } from 'lucide-react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Checkbox } from '@/components/Checkbox';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogTitle } from '@/components/Dialog';
import { useNotice, useUndoToast } from '@/components/Toast';
import { SaveError, useAction } from '@/entity/adapter/useAction';

import type { RecordApi } from '@/entity/core/types';

import type { Task, TaskPatch } from './types';

type Props = {
    task: Pick<Task, 'id' | 'title' | 'revision' | 'status'>;
    /**
     * How the record's own panel steps aside once its task is done: completing takes the task out
     * of the view, so a panel left open would strand it.
     */
    panel?: Pick<RecordApi<TaskPatch>, 'settled' | 'revision' | 'close'>;
    /** A line of a checklist: its receipt says so. */
    subtask?: boolean;
    /** The page prop a completion asks for again: Home's summary rather than the task list. */
    list?: string;
};

// Ported from Enan's TaskToggle (TASKS-B02a, B02b). Completing is reversible, so it reports itself
// with an Undo that puts the task, and every subtask the same operation completed, back to the
// status each held. Reopening is the reader's own command in the other direction and carries no
// toast: it is not an undo, and it lands on next action wherever the task came from.
export function TaskToggle({ task, panel, subtask = false, list = 'tasks' }: Props) {
    const t = useTranslations('tasks');
    const errors = useTranslations('errors');
    const common = useTranslations('common');
    const act = useAction(list);
    const offerUndo = useUndoToast();
    const notice = useNotice();
    const [pending, setPending] = useState(false);
    // TASKS-A03: how many open subtasks the server refused the completion over.
    const [open, setOpen] = useState<number | null>(null);
    const completed = task.status === 'completed';
    const url = `/tasks/${task.id}`;

    async function complete(force: boolean) {
        const op = crypto.randomUUID();

        await act('post', `${url}/completion`, { revision: panel?.revision() ?? task.revision, op, force });
        // The panel goes first, so the receipt lands on the list.
        panel?.close();
        offerUndo({
            message:
                force && open
                    ? t('completedWithSubtasksToast', { count: open })
                    : t(subtask ? 'subtaskCompletedToast' : 'completedToast'),
            labels: { undo: common('undo'), failed: t('undoCompleteFailed') },
            undo: () => act('delete', `${url}/completion`, { op }),
        });
    }

    async function toggle(force = false) {
        setPending(true);

        try {
            await (completed
                ? act('post', `${url}/reopening`, { revision: panel?.revision() ?? task.revision })
                : complete(force));
            setOpen(null);
        } catch (error) {
            const fields = error instanceof SaveError ? error.fields : {};
            const subtasks = error instanceof SaveError && fields.subtasks ? Number(error.detail.open_subtasks) : 0;

            if (subtasks > 0) {
                setOpen(subtasks);
            } else {
                setOpen(null);
                notice(fields.revision ? errors('conflict') : common('error'));
            }
        } finally {
            setPending(false);
        }
    }

    return (
        <>
            {panel ? (
                <Button
                    disabled={pending}
                    className="h-11 bg-accent px-5 text-on-accent hover:bg-accent/90"
                    onClick={() => panel.settled(() => void toggle())}
                >
                    {completed ? <RotateCcw aria-hidden /> : <Check aria-hidden />}
                    {t(completed ? 'reopenTask' : 'completeTask')}
                </Button>
            ) : (
                <Checkbox
                    className={subtask ? 'entity-check entity-check-sm rounded-full' : 'entity-check rounded-full'}
                    // The box answers at once and settles when the server does.
                    checked={pending ? !completed : completed}
                    disabled={pending}
                    aria-label={t(completed ? 'reopenNamed' : 'completeNamed', { name: task.title })}
                    onCheckedChange={() => void toggle()}
                />
            )}
            {/* The one confirmation that stays: it authorizes a change to records not on screen. */}
            <Dialog open={open !== null} onOpenChange={(next) => !next && setOpen(null)}>
                <DialogContent closeLabel={common('close')}>
                    <DialogTitle>{t('completeParent')}</DialogTitle>
                    <DialogDescription>{t('openChildren', { count: open ?? 0 })}</DialogDescription>
                    <DialogFooter>
                        <Button variant="ghost" onClick={() => setOpen(null)}>
                            {common('cancel')}
                        </Button>
                        <Button disabled={pending} onClick={() => void toggle(true)}>
                            {t('completeAll')}
                        </Button>
                    </DialogFooter>
                </DialogContent>
            </Dialog>
        </>
    );
}
