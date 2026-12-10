import { AlarmClock, AlarmClockOff } from 'lucide-react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { DatePicker } from '@/components/DatePicker';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/Popover';
import { useNotice, useUndoToast } from '@/components/Toast';
import { SaveError, useAction } from '@/entity/adapter/useAction';
import type { RecordApi } from '@/entity/core/types';
import { cn } from '@/lib/cn';
import { addDays } from '@/lib/days';
import { usePlainDate } from '@/lib/format';

import type { TaskPatch, TaskRecord } from './types';

type Props = {
    task: TaskRecord;
    today: string;
    api: RecordApi<TaskPatch>;
};

const PRESETS = [
    { key: 'snoozeTomorrow', days: 1 },
    { key: 'snoozeWeek', days: 7 },
    { key: 'snoozeTwoWeeks', days: 14 },
    { key: 'snoozeMonth', days: 30 },
] as const;

/** Top-bar icon trigger for snoozing an open task or changing its wake-up date. */
export function TaskSnoozeButton({ task, today, api }: Props) {
    const t = useTranslations('tasks');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    const act = useAction('tasks');
    const offerUndo = useUndoToast();
    const notice = useNotice();
    const plainDate = usePlainDate();
    const [open, setOpen] = useState(false);
    const [pending, setPending] = useState(false);

    if (
        task.deleted_at !== null ||
        task.status === 'completed' ||
        task.status === 'closed' ||
        task.can_edit === false
    ) {
        return null;
    }

    const snoozed = task.snoozed_until ?? null;
    const label = t(snoozed ? 'snoozeChange' : 'snooze');

    function snooze(until: string) {
        if (until <= today) {
            notice(t('snoozeFutureRequired'));
            return;
        }

        setOpen(false);
        api.settled(() => {
            void (async () => {
                setPending(true);
                try {
                    const wasSnoozed = snoozed !== null;
                    const revision = api.revision();

                    await act('post', `/tasks/${task.id}/snooze`, { until, revision });

                    if (!wasSnoozed) {
                        api.close();
                        offerUndo({
                            message: t('snoozedToast', { date: plainDate(until) }),
                            labels: { undo: common('undo'), failed: t('undoSnoozeFailed') },
                            undo: () => act('delete', `/tasks/${task.id}/snooze`, { revision: revision + 1 }),
                        });
                    }
                } catch (error) {
                    const fields = error instanceof SaveError ? error.fields : {};
                    notice(
                        fields.revision
                            ? errors('conflict')
                            : fields.until
                              ? t('snoozeFutureRequired')
                              : common('error'),
                    );
                } finally {
                    setPending(false);
                }
            })();
        });
    }

    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger
                render={
                    <Button
                        variant="ghost"
                        size="icon-sm"
                        disabled={pending}
                        aria-label={label}
                        title={label}
                        className={cn('rounded-full max-lg:size-9', snoozed && 'text-accent hover:text-accent')}
                    />
                }
            >
                <AlarmClock className="size-4" aria-hidden={true} />
            </PopoverTrigger>
            <PopoverContent align="end" surface="elevated" className="grid w-64 gap-1 p-1.5">
                {PRESETS.map(({ key, days }) => {
                    const target = addDays(today, days);
                    return (
                        <button
                            key={key}
                            type="button"
                            className="press-wash flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-start text-sm text-text transition-colors hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring/50 focus-visible:outline-none"
                            onClick={() => snooze(target)}
                        >
                            <span>{t(key)}</span>
                            <span className="text-xs text-text-muted tabular-nums">{plainDate(target)}</span>
                        </button>
                    );
                })}
                <div className="my-1 border-t border-border/60" />
                <div className="px-1 pb-0.5">
                    <DatePicker
                        value={snoozed}
                        today={today}
                        label={t('snoozePickDate')}
                        size="sm"
                        onChange={(day) => {
                            if (day) {
                                snooze(day);
                            }
                        }}
                    />
                </div>
            </PopoverContent>
        </Popover>
    );
}

/** Subtle status strip shown inside the record only while a task is snoozed. */
export function TaskSnoozeBanner({ task, api }: Omit<Props, 'today'>) {
    const t = useTranslations('tasks');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    const act = useAction('tasks');
    const notice = useNotice();
    const plainDate = usePlainDate();
    const [pending, setPending] = useState(false);

    if (task.deleted_at !== null || task.status === 'completed' || task.status === 'closed' || !task.snoozed_until) {
        return null;
    }

    function wake() {
        api.settled(() => {
            void (async () => {
                setPending(true);
                try {
                    await act('delete', `/tasks/${task.id}/snooze`, { revision: api.revision() });
                    notice(t('wokeToast'));
                } catch (error) {
                    const fields = error instanceof SaveError ? error.fields : {};
                    notice(fields.revision ? errors('conflict') : common('error'));
                } finally {
                    setPending(false);
                }
            })();
        });
    }

    return (
        <div className="-mb-3 flex flex-wrap items-center justify-between gap-2 rounded-xl bg-accent/10 px-3 py-2 text-xs text-accent">
            <span className="inline-flex items-center gap-1.5 font-medium">
                <AlarmClock aria-hidden={true} className="size-3.5 shrink-0" />
                {t('snoozedUntil', { date: plainDate(task.snoozed_until) })}
            </span>
            {task.can_edit !== false && (
                <Button
                    variant="ghost"
                    size="sm"
                    disabled={pending}
                    className="h-6 gap-1.5 rounded-full px-2 text-xs text-accent hover:bg-accent/15 hover:text-accent"
                    onClick={wake}
                >
                    <AlarmClockOff aria-hidden={true} className="size-3.5" />
                    {t('wakeNow')}
                </Button>
            )}
        </div>
    );
}
