import { router } from '@inertiajs/react';
import { Link2, Unlink } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Menu, MenuContent, MenuItem, MenuTrigger } from '@/components/Menu';
import { RecordSection } from '@/components/RecordSection';
import { useNotice } from '@/components/Toast';
import { useAction } from '@/entity/adapter/useAction';
import { LinkedTasks } from '@/pages/tasks/LinkedTasks';

import type { NoteRecord } from './types';

type Props = {
    note: NoteRecord;
    /** TASKS-B22: the tasks the note can take (undefined while loading on demand). */
    attachable?: { id: string; title: string }[];
};

// NOTES-B09: the tasks that came out of a note, using the shared frosted LinkedTasks sheet. A task
// is added inline by its title alone, an existing one is attached from the same footer row, and
// either is completed or let go here.
export function NoteTasks({ note, attachable }: Props) {
    const t = useTranslations('notes');
    const common = useTranslations('common');
    const act = useAction('notes');
    const notice = useNotice();
    const deleted = note.deleted_at !== null;
    const locked = deleted || note.can_edit === false;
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

    if (locked && note.tasks.length === 0) {
        return null;
    }

    return (
        <RecordSection
            title={t('tasks')}
            ruled={true}
            aside={
                note.tasks.length > 0 && (
                    <span
                        className="rounded-md bg-text/8 px-1.5 py-px text-[0.6875rem] font-medium tabular-nums"
                        title={t('taskCounts', { open: note.tasks.length - done, done })}
                    >
                        <span aria-hidden={true}>{`${done}/${note.tasks.length}`}</span>
                        <span className="sr-only">{t('taskCounts', { open: note.tasks.length - done, done })}</span>
                    </span>
                )
            }
        >
            <LinkedTasks
                tasks={note.tasks}
                from={note.title}
                add={locked ? undefined : (title) => run('post', url, { title })}
                addLabel={t('taskTitle')}
                addPlaceholder={t('addTask')}
                rowAction={
                    locked
                        ? undefined
                        : (task) => (
                              <Button
                                  variant="ghost"
                                  size="icon-sm"
                                  className="size-7 rounded-full text-text-muted/60 opacity-0 transition-opacity group-focus-within/linked:opacity-100 group-hover/linked:opacity-100 hover:text-text pointer-coarse:size-10 pointer-coarse:opacity-100"
                                  aria-label={t('detachNamed', { name: task.title })}
                                  title={t('detachNamed', { name: task.title })}
                                  onClick={() => void run('delete', `${url}/${task.id}`)}
                              >
                                  <Unlink className="size-3.5" />
                              </Button>
                          )
                }
                addAside={
                    locked ? undefined : (
                        /* The list is asked for when it is opened, so it holds what can be attached now. */
                        <Menu onOpenChange={(open) => open && router.reload({ only: ['attachable_tasks'] })}>
                            <MenuTrigger
                                render={
                                    <Button
                                        variant="ghost"
                                        size="sm"
                                        className="h-7 shrink-0 rounded-full px-2.5 text-xs text-text-muted hover:text-text"
                                    />
                                }
                            >
                                <Link2 aria-hidden={true} className="size-3.5" />
                                {t('attachTask')}
                            </MenuTrigger>
                            <MenuContent className="max-h-72 max-w-80 overflow-y-auto">
                                {attachable === undefined ? (
                                    <MenuItem disabled={true}>{common('loading')}</MenuItem>
                                ) : attachable.length === 0 ? (
                                    <MenuItem disabled={true}>{t('nothingToAttach')}</MenuItem>
                                ) : (
                                    attachable.map((task) => (
                                        <MenuItem key={task.id} onClick={() => void run('put', `${url}/${task.id}`)}>
                                            <bdi className="truncate">{task.title}</bdi>
                                        </MenuItem>
                                    ))
                                )}
                            </MenuContent>
                        </Menu>
                    )
                }
            />
        </RecordSection>
    );
}
