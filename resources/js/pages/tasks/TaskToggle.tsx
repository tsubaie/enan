import { Check, RotateCcw } from 'lucide-react';
import { useRef, useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Checkbox } from '@/components/Checkbox';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogTitle } from '@/components/Dialog';
import { useNotice, useUndoToast } from '@/components/Toast';
import { SaveError, useAction } from '@/entity/adapter/useAction';

import { still } from '@/entity/core/use-slide';
import type { RecordApi } from '@/entity/core/types';

import type { Task, TaskPatch } from './types';

// A successful refresh can remove the row before the animation finishes.
function celebrate(origin: DOMRect | undefined) {
    if (!origin || still() || !Element.prototype.animate) return;

    for (let i = 0; i < 8; i++) {
        const spark = document.createElement('span');
        spark.setAttribute('aria-hidden', 'true');
        spark.className = 'pointer-events-none fixed z-[60] h-1.5 w-1 rounded-full';
        spark.style.left = `${origin.left + origin.width / 2 - 2}px`;
        spark.style.top = `${origin.top + origin.height / 2 - 3}px`;
        spark.style.background = i % 2 ? 'var(--accent)' : 'var(--success)';
        spark.style.rotate = `${i * 45 + 15}deg`;
        document.body.append(spark);

        const animation = spark.animate(
            [
                { transform: 'translateY(-10px) scale(0.5)', opacity: 0 },
                { transform: 'translateY(-20px)', opacity: 1, offset: 0.22 },
                { transform: `translateY(-${i % 2 ? 35 : 42}px) scale(0.4)`, opacity: 0 },
            ],
            { duration: 480, easing: 'ease-out' },
        );
        animation.onfinish = animation.oncancel = () => spark.remove();
    }
}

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
    const checkbox = useRef<HTMLElement>(null);
    const [pending, setPending] = useState(false);
    // TASKS-A03: how many open subtasks the server refused the completion over.
    const [open, setOpen] = useState<number | null>(null);
    const completed = task.status === 'completed';
    const url = `/tasks/${task.id}`;

    async function complete(force: boolean, source: Element | null) {
        const origin = source?.getBoundingClientRect();
        const op = crypto.randomUUID();

        await act('post', `${url}/completion`, { revision: panel?.revision() ?? task.revision, op, force });
        // The panel goes first, so the receipt lands on the list.
        panel?.close();
        offerUndo({
            completion: true,
            message:
                force && open
                    ? t('completedWithSubtasksToast', { count: open })
                    : t(subtask ? 'subtaskCompletedToast' : 'completedToast'),
            labels: { undo: common('undo'), failed: t('undoCompleteFailed') },
            undo: () => act('delete', `${url}/completion`, { op }),
        });
        celebrate(origin);
    }

    async function toggle(source: Element | null, force = false) {
        setPending(true);

        try {
            await (completed
                ? act('post', `${url}/reopening`, { revision: panel?.revision() ?? task.revision })
                : complete(force, source));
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
                    variant={completed ? 'outline' : 'primary'}
                    className={completed ? 'h-11 px-5' : 'task-complete h-11'}
                    onClick={(event) => {
                        const icon = event.currentTarget.querySelector('svg');
                        panel.settled(() => void toggle(icon));
                    }}
                >
                    {completed ? <RotateCcw aria-hidden /> : <Check aria-hidden />}
                    <span>{t(completed ? 'reopenTask' : 'completeTask')}</span>
                </Button>
            ) : (
                <Checkbox
                    ref={checkbox}
                    data-task-toggle={true}
                    className={subtask ? 'entity-check entity-check-sm rounded-full' : 'entity-check rounded-full'}
                    // The box answers at once and settles when the server does.
                    checked={pending ? !completed : completed}
                    disabled={pending}
                    aria-label={t(completed ? 'reopenNamed' : 'completeNamed', { name: task.title })}
                    onCheckedChange={() => void toggle(checkbox.current)}
                />
            )}
            {/* The one confirmation that stays: it authorizes a change to records not on screen. */}
            <Dialog open={open !== null} onOpenChange={(next) => !next && setOpen(null)}>
                <DialogContent className="task-dialog" closeLabel={common('close')}>
                    <DialogTitle>{t('completeParent')}</DialogTitle>
                    <DialogDescription>{t('openChildren', { count: open ?? 0 })}</DialogDescription>
                    <DialogFooter>
                        <Button variant="ghost" onClick={() => setOpen(null)}>
                            {common('cancel')}
                        </Button>
                        <Button
                            className="task-complete h-11"
                            disabled={pending}
                            onClick={(event) => void toggle(event.currentTarget, true)}
                        >
                            <Check aria-hidden />
                            <span>{t('completeAll')}</span>
                        </Button>
                    </DialogFooter>
                </DialogContent>
            </Dialog>
        </>
    );
}
