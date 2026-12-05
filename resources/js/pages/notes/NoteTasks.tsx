import { Link, router } from '@inertiajs/react';
import { Link2, Unlink } from 'lucide-react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Input } from '@/components/Input';
import { Menu, MenuContent, MenuItem, MenuTrigger } from '@/components/Menu';
import { RecordSection } from '@/components/RecordSection';
import { useNotice } from '@/components/Toast';
import { useAction } from '@/entity/adapter/useAction';
import { cn } from '@/lib/cn';
import { TaskToggle } from '@/pages/tasks/TaskToggle';

import type { NoteRecord } from './types';

type Props = {
    note: NoteRecord;
    /** TASKS-B22: the tasks the note can take. */
    attachable: { id: string; title: string }[];
};

// NOTES-B09: the tasks that came out of a note, in the note. A task is added by its title alone, an
// existing one is attached, and either is completed or let go here; the rest of a task is edited in
// its own record, which its title opens.
export function NoteTasks({ note, attachable }: Props) {
    const t = useTranslations('notes');
    const common = useTranslations('common');
    const act = useAction('notes');
    const notice = useNotice();
    const [title, setTitle] = useState('');
    const deleted = note.deleted_at !== null;
    const done = note.tasks.filter((task) => task.status === 'completed').length;
    const url = `/notes/${note.id}/tasks`;

    const run = (method: 'post' | 'put' | 'delete', to: string, data?: Record<string, unknown>) =>
        act(method, to, data).then(
            () => true,
            () => {
                notice(common('error'));

                return false;
            },
        );

    if (deleted && note.tasks.length === 0) {
        return null;
    }

    return (
        <RecordSection
            title={t('tasks')}
            ruled={true}
            aside={
                note.tasks.length > 0 && (
                    <span
                        className="font-normal tabular-nums"
                        title={t('taskCounts', { open: note.tasks.length - done, done })}
                    >
                        <span aria-hidden={true}>{`${done}/${note.tasks.length}`}</span>
                        <span className="sr-only">{t('taskCounts', { open: note.tasks.length - done, done })}</span>
                    </span>
                )
            }
        >
            <ul className="record-lines grid min-w-0">
                {note.tasks.map((task) => (
                    <li
                        key={task.id}
                        className="flex min-h-8 min-w-0 items-center rounded-lg pe-1 text-sm pointer-coarse:min-h-11"
                    >
                        <span className="flex w-11 shrink-0 justify-center">
                            <TaskToggle task={task} />
                        </span>
                        <Link
                            href={`/tasks?view=all&panel=${task.id}`}
                            className="min-w-0 flex-1 truncate rounded-md px-2 py-1 outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
                        >
                            <bdi className={cn(task.status === 'completed' && 'text-text-muted line-through')}>
                                {task.title}
                            </bdi>
                        </Link>
                        {!deleted && (
                            <Button
                                variant="ghost"
                                size="icon-sm"
                                className="text-text-muted pointer-coarse:size-10"
                                aria-label={t('detachNamed', { name: task.title })}
                                title={t('detachNamed', { name: task.title })}
                                onClick={() => void run('delete', `${url}/${task.id}`)}
                            >
                                <Unlink />
                            </Button>
                        )}
                    </li>
                ))}
            </ul>
            {!deleted && (
                <form
                    className="flex min-w-0 items-center gap-2 ps-11"
                    onSubmit={(event) => {
                        event.preventDefault();

                        if (title.trim()) {
                            // The title stays until the task is there: a refusal leaves it to send again.
                            void run('post', url, { title: title.trim() }).then((added) => added && setTitle(''));
                        }
                    }}
                >
                    <Input
                        value={title}
                        maxLength={500}
                        aria-label={t('taskTitle')}
                        placeholder={t('addTask')}
                        className="h-8 min-w-0 flex-1"
                        onChange={(event) => setTitle(event.target.value)}
                    />
                    {/* The list is asked for when it is opened, so it holds what can be attached now. */}
                    <Menu onOpenChange={(open) => open && router.reload({ only: ['attachable_tasks'] })}>
                        <MenuTrigger render={<Button variant="ghost" size="sm" className="shrink-0" />}>
                            <Link2 aria-hidden={true} />
                            {t('attachTask')}
                        </MenuTrigger>
                        <MenuContent className="max-h-72 max-w-80 overflow-y-auto">
                            {attachable.length === 0 && <MenuItem disabled={true}>{t('nothingToAttach')}</MenuItem>}
                            {attachable.map((task) => (
                                <MenuItem key={task.id} onClick={() => void run('put', `${url}/${task.id}`)}>
                                    <bdi className="truncate">{task.title}</bdi>
                                </MenuItem>
                            ))}
                        </MenuContent>
                    </Menu>
                </form>
            )}
        </RecordSection>
    );
}
