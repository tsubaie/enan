import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogTitle } from '@/components/Dialog';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { SaveError, submit } from '@/entity/adapter/useAction';
import type { BulkAction } from '@/entity/core/types';

import type { Task } from './types';

// TASKS-B09: the bulk bar's "Group under a new parent". The rows on screen are top-level tasks, so
// the one thing that rules a selection out is a task that already has a checklist (TASKS-I01).
export function useGroupAction(): BulkAction<Task> {
    const t = useTranslations('tasks');

    return {
        id: 'group',
        label: t('group'),
        enabled: (tasks) => tasks.length >= 2 && tasks.every((task) => !task.subtasks),
        render: (tasks, finish) => <GroupDialog tasks={tasks} finish={finish} />,
    };
}

type Props = { tasks: Task[]; finish: (clear: boolean) => void };

function GroupDialog({ tasks, finish }: Props) {
    const t = useTranslations('tasks');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    const [title, setTitle] = useState('');
    const [pending, setPending] = useState(false);
    const [missing, setMissing] = useState(false);
    // The server's refusal: the titles of the tasks that cannot become subtasks.
    const [refused, setRefused] = useState<string[] | null>(null);

    async function group() {
        const name = title.trim();

        setMissing(name === '');

        if (name === '') {
            return;
        }

        setPending(true);
        setRefused(null);

        try {
            // The tasks arrive in the order the list shows them, which is the order they keep.
            await submit('/tasks/groups', { title: name, ids: tasks.map((task) => task.id) });
            finish(true);
        } catch (error) {
            const titles = error instanceof SaveError ? error.detail.refused : null;

            setRefused(Array.isArray(titles) ? titles.map(String) : []);
        } finally {
            setPending(false);
        }
    }

    return (
        <Dialog open={true} onOpenChange={(next) => !next && finish(false)}>
            <DialogContent closeLabel={common('close')}>
                <DialogTitle>{t('group')}</DialogTitle>
                <DialogDescription>{t('groupDescription')}</DialogDescription>
                <form
                    className="grid gap-4"
                    onSubmit={(event) => {
                        event.preventDefault();
                        void group();
                    }}
                >
                    <Field label={t('title')} error={missing ? common('titleRequired') : undefined}>
                        {(control) => (
                            <Input
                                {...control}
                                maxLength={500}
                                autoFocus={true}
                                value={title}
                                onChange={(event) => setTitle(event.target.value)}
                            />
                        )}
                    </Field>
                    {refused !== null && (
                        <ErrorPanel>
                            {errors('rule_violation')}
                            {refused.length > 0 && (
                                <span className="mt-1 block whitespace-pre-line">{refused.join('\n')}</span>
                            )}
                        </ErrorPanel>
                    )}
                    <DialogFooter>
                        <Button variant="outline" onClick={() => finish(false)}>
                            {common('cancel')}
                        </Button>
                        <Button type="submit" disabled={pending}>
                            {common('create')}
                        </Button>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}
