import { addDays } from '@/lib/days';

export type When = 'any' | 'today' | 'yesterday' | 'days7' | 'days30' | 'this_month' | 'last_month' | 'custom';
export const whens: When[] = ['any', 'today', 'yesterday', 'days7', 'days30', 'this_month', 'last_month', 'custom'];

const firstOfMonth = (day: string) => `${day.slice(0, 8)}01`;

/** ADMIN-B73: the first and last day a span names, counted from today where the office works. */
export function spanOf(
    when: When,
    today: string,
    custom: [string | null, string | null],
): [string | null, string | null] {
    const lastOfPrevious = addDays(firstOfMonth(today), -1);
    const spans: Record<When, [string | null, string | null]> = {
        any: [null, null],
        today: [today, today],
        yesterday: [addDays(today, -1), addDays(today, -1)],
        days7: [addDays(today, -6), today],
        days30: [addDays(today, -29), today],
        this_month: [firstOfMonth(today), today],
        last_month: [firstOfMonth(lastOfPrevious), lastOfPrevious],
        custom,
    };

    return spans[when];
}

// The port writes an action as `subject.done`; these are the original's words for what was done.
const verbs: Record<string, string> = {
    added: 'add',
    created: 'create',
    updated: 'update',
    deleted: 'delete',
    restored: 'restore',
    archived: 'archive',
    completed: 'complete',
    completion_undone: 'undo_complete',
    reopened: 'reopen',
    subtasks_reordered: 'reorder',
    cancelled: 'cancel',
    retried: 'retry',
    purged: 'purge',
    downloaded: 'download',
    tested: 'test',
    reconciled: 'reconcile',
    enabled: 'enable',
    disabled: 'disable',
    two_factor_enabled: 'two_factor_enable',
    two_factor_disabled: 'two_factor_disable',
    two_factor_recovery_codes_regenerated: 'two_factor_regenerate',
    paused: 'pause',
    resumed: 'resume',
    index_cleared: 'clear_index',
    update_check: 'update_check',
    update_install: 'update_install',
};
const subjects: Record<string, string> = { job: 'jobs' };

/**
 * ADMIN-B43: an action as the message keys that say it in words: the key of what was done and the
 * key of what it was done to, either `null` where the catalog has no word and the raw one is shown.
 */
export function wordsOf(action: string): {
    subject: string;
    verb: string;
    actionKey: string | null;
    entityKey: string;
} {
    const [subject = '', verb = ''] = action.split('.');
    const saved = verb === 'saved' || verb === 'removed';
    const actionKey = saved ? `${subject}_${verb === 'saved' ? 'save' : 'remove'}` : (verbs[verb] ?? null);

    return { subject, verb, actionKey, entityKey: subjects[subject] ?? subject };
}

/** The day an entry falls on where the office works, `YYYY-MM-DD`. */
export function dayIn(timeZone: string, at: string): string {
    return new Intl.DateTimeFormat('en-CA', { timeZone, year: 'numeric', month: '2-digit', day: '2-digit' }).format(
        new Date(at),
    );
}
