import { Form } from '@inertiajs/react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogTitle } from '@/components/Dialog';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import type { BulkAction } from '@/entity/core/types';

import { progressOf, type Task } from './types';

// TASKS-B09: the bulk bar's "Group under a new parent". The rows on screen are top-level tasks, so
// the one thing that rules a selection out is a task that already has a checklist (TASKS-I01).
export function useGroupAction(): BulkAction<Task> {
    const t = useTranslations('tasks');

    return {
        id: 'group',
        label: t('group'),
        enabled: (tasks) => tasks.length >= 2 && tasks.every((task) => !progressOf(task)),
        render: (tasks, finish) => <GroupDialog tasks={tasks} finish={finish} />,
    };
}

type Props = { tasks: Task[]; finish: (clear: boolean) => void };

function GroupDialog({ tasks, finish }: Props) {
    const t = useTranslations('tasks');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    // The server's refusal: the titles of the tasks that cannot become subtasks.
    const [refused, setRefused] = useState<string[]>([]);
    const [missing, setMissing] = useState(false);

    return (
        <Dialog open={true} onOpenChange={(next) => !next && finish(false)}>
            <DialogContent className="task-dialog" closeLabel={common('close')}>
                <DialogTitle>{t('group')}</DialogTitle>
                <DialogDescription>{t('groupDescription')}</DialogDescription>
                <Form
                    action="/tasks/groups"
                    method="post"
                    className="grid gap-4"
                    noValidate
                    options={{ preserveScroll: true }}
                    // The tasks arrive in the order the list shows them, which is the order they keep.
                    transform={(data) => ({
                        title: String(data.title ?? '').trim(),
                        ids: tasks.map((task) => task.id),
                    })}
                    // A dialog without a title is not sent: the field says so in the reader's language.
                    onBefore={(visit) => {
                        const titled = (visit.data as { title?: string }).title !== '';

                        setMissing(!titled);

                        return titled;
                    }}
                    onStart={() => setRefused([])}
                    // Flashed data arrives before the errors it explains.
                    onFlash={(flash) => setRefused(Array.isArray(flash.refused) ? flash.refused.map(String) : [])}
                    onSuccess={() => finish(true)}
                >
                    {({ errors: failed, processing }) => (
                        <>
                            <Field
                                label={t('title')}
                                error={missing || failed.title ? common('titleRequired') : undefined}
                            >
                                {(control) => <Input {...control} name="title" maxLength={500} autoFocus={true} />}
                            </Field>
                            {Object.keys(failed).some((field) => field !== 'title') && (
                                <ErrorPanel>
                                    {errors('rule_violation')}
                                    {refused.length > 0 && (
                                        <span className="mt-1 block whitespace-pre-line">{refused.join('\n')}</span>
                                    )}
                                </ErrorPanel>
                            )}
                            <DialogFooter>
                                <Button variant="ghost" onClick={() => finish(false)}>
                                    {common('cancel')}
                                </Button>
                                <Button type="submit" disabled={processing}>
                                    {common('create')}
                                </Button>
                            </DialogFooter>
                        </>
                    )}
                </Form>
            </DialogContent>
        </Dialog>
    );
}
