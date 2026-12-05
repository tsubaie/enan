import { ArrowDown, ArrowUp, CornerLeftUp, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Input } from '@/components/Input';
import { useNotice, useUndoToast } from '@/components/Toast';
import { SaveError, useAction } from '@/entity/adapter/useAction';
import { cn } from '@/lib/cn';

import { TaskToggle } from './TaskToggle';
import type { Subtask, TaskRecord } from './types';

// TASKS-B08: the record's checklist. Each line is a task of its own, so its toggle, its title, its
// place, "Make a task" and the trash each write that one subtask, and the record is asked for
// again. Order is changed with buttons, which work the same by pointer, keyboard and touch.
export function Subtasks({ task }: { task: TaskRecord }) {
    const t = useTranslations('tasks');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    const act = useAction('tasks');
    const offerUndo = useUndoToast();
    const notice = useNotice();
    const [pending, setPending] = useState(false);
    const subtasks = task.subtasks;
    const done = subtasks.filter((subtask) => subtask.status === 'completed').length;
    const readOnly = task.deleted_at !== null;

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

    const move = (index: number, by: -1 | 1) =>
        run(async () => {
            const ids = subtasks.map((subtask) => subtask.id);
            const [moved] = ids.splice(index, 1);

            if (moved) {
                ids.splice(index + by, 0, moved);
                await act('put', `/tasks/${task.id}/subtask-order`, { ids });
            }
        });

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

    if (readOnly && subtasks.length === 0) {
        return null;
    }

    return (
        <section aria-label={t('subtasks')} className="grid min-w-0 gap-2 px-2">
            <h3 className="flex items-baseline gap-2 text-xs font-medium text-text-muted">
                {t('subtasks')}
                {subtasks.length > 0 && (
                    <span className="font-normal tabular-nums" title={t('progress', { done, total: subtasks.length })}>
                        {t('progressShort', { done, total: subtasks.length })}
                    </span>
                )}
            </h3>
            {subtasks.length > 0 && (
                <ul className="grid min-w-0">
                    {subtasks.map((subtask, index) => (
                        <li key={subtask.id} className="group/subtask flex min-h-9 min-w-0 items-center gap-2">
                            {!readOnly && <TaskToggle task={subtask} subtask={true} />}
                            <SubtaskTitle
                                subtask={subtask}
                                readOnly={readOnly}
                                save={(title) =>
                                    run(() =>
                                        act('patch', `/tasks/${subtask.id}`, { revision: subtask.revision, title }),
                                    )
                                }
                            />
                            {!readOnly && (
                                <div className="flex shrink-0 opacity-60 group-focus-within/subtask:opacity-100 group-hover/subtask:opacity-100">
                                    <LineButton
                                        label={common('moveEarlier', { name: subtask.title })}
                                        disabled={pending || index === 0}
                                        onClick={() => void move(index, -1)}
                                    >
                                        <ArrowUp aria-hidden={true} />
                                    </LineButton>
                                    <LineButton
                                        label={common('moveLater', { name: subtask.title })}
                                        disabled={pending || index === subtasks.length - 1}
                                        onClick={() => void move(index, 1)}
                                    >
                                        <ArrowDown aria-hidden={true} />
                                    </LineButton>
                                    <LineButton
                                        label={`${t('convert')}: ${subtask.title}`}
                                        disabled={pending}
                                        onClick={() =>
                                            void run(() =>
                                                act('post', `/tasks/${subtask.id}/promotion`, {
                                                    revision: subtask.revision,
                                                }),
                                            )
                                        }
                                    >
                                        <CornerLeftUp className="rtl:-scale-x-100" aria-hidden={true} />
                                    </LineButton>
                                    <LineButton
                                        label={`${common('delete')}: ${subtask.title}`}
                                        disabled={pending}
                                        onClick={() => void trash(subtask)}
                                    >
                                        <Trash2 aria-hidden={true} />
                                    </LineButton>
                                </div>
                            )}
                        </li>
                    ))}
                </ul>
            )}
            {!readOnly && (
                <AddSubtask
                    label={t('subtaskTitle')}
                    placeholder={t('addSubtask')}
                    add={(title) => run(() => act('post', '/tasks', { title, parent_id: task.id }))}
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
        </section>
    );
}

type LineButtonProps = { label: string; disabled: boolean; onClick: () => void; children: React.ReactNode };

function LineButton({ label, children, ...props }: LineButtonProps) {
    return (
        <Button size="icon-xs" variant="ghost" aria-label={label} title={label} {...props}>
            {children}
        </Button>
    );
}

type TitleProps = { subtask: Subtask; readOnly: boolean; save: (title: string) => Promise<void> };

// Saves on leave, as the record's own title does. A completed line is read, not edited.
function SubtaskTitle({ subtask, readOnly, save }: TitleProps) {
    const t = useTranslations('tasks');
    const completed = subtask.status === 'completed';

    if (readOnly || completed) {
        return (
            <bdi className={cn('min-w-0 flex-1 truncate px-2 text-sm', completed && 'text-text-muted line-through')}>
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
            className="plaintext h-8 min-w-0 flex-1 border-transparent px-2 hover:border-input dark:bg-transparent"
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

type AddProps = { label: string; placeholder: string; add: (title: string) => Promise<void> };

// Enter adds the line and keeps the field, so a checklist is typed one line after another. It is
// a write on the open record like the lines above it, not a form that is filled in and then sent.
function AddSubtask({ label, placeholder, add }: AddProps) {
    const [title, setTitle] = useState('');

    return (
        <Input
            value={title}
            maxLength={500}
            enterKeyHint="enter"
            aria-label={label}
            placeholder={placeholder}
            className="plaintext h-8 px-2"
            onChange={(event) => setTitle(event.target.value)}
            onKeyDown={(event) => {
                const next = title.trim();

                if (event.key === 'Enter' && !event.nativeEvent.isComposing && next !== '') {
                    setTitle('');
                    void add(next);
                }
            }}
        />
    );
}
