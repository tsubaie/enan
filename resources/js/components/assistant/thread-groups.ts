import type { ThreadSummary } from './types';

export type ThreadGroupKey = 'groupToday' | 'groupYesterday' | 'groupWeek' | 'groupEarlier';
export type ThreadGroup = { key: ThreadGroupKey; threads: ThreadSummary[] };

const order: ThreadGroupKey[] = ['groupToday', 'groupYesterday', 'groupWeek', 'groupEarlier'];

function groupOf(at: number, now: Date): ThreadGroupKey {
    // Calendar days in the reader's own zone; the Date constructor carries any clock change.
    const midnight = (daysAgo: number) =>
        new Date(now.getFullYear(), now.getMonth(), now.getDate() - daysAgo).getTime();

    if (at >= midnight(0)) return 'groupToday';
    if (at >= midnight(1)) return 'groupYesterday';
    if (at >= midnight(7)) return 'groupWeek';

    return 'groupEarlier';
}

/** ASST-B09: conversations newest first, under the day they were last used. Empty groups are left out. */
export function groupThreads(threads: ThreadSummary[], now: Date): ThreadGroup[] {
    const newest = [...threads].sort((a, b) => Date.parse(b.last_activity_at) - Date.parse(a.last_activity_at));

    return order
        .map((key) => ({
            key,
            threads: newest.filter((thread) => groupOf(Date.parse(thread.last_activity_at), now) === key),
        }))
        .filter((group) => group.threads.length > 0);
}
