import { expect, test } from 'vite-plus/test';

import { groupThreads } from './thread-groups';
import type { ThreadSummary } from './types';

const now = new Date(2026, 11, 29, 9, 30);

function thread(id: string, at: Date): ThreadSummary {
    return {
        id,
        title: id,
        context: null,
        to_review: false,
        archived_at: null,
        deleted_at: null,
        last_activity_at: at.toISOString(),
        created_at: at.toISOString(),
    };
}

test('ASST-B09: conversations are grouped by calendar day, newest first, without empty groups', () => {
    const groups = groupThreads(
        [
            thread('week', new Date(2026, 11, 22, 0, 0)),
            thread('last-night', new Date(2026, 11, 28, 23, 59)),
            thread('midnight', new Date(2026, 11, 29, 0, 0)),
            thread('just-now', new Date(2026, 11, 29, 9, 29)),
        ],
        now,
    );

    expect(groups.map((group) => [group.key, group.threads.map((item) => item.id)])).toEqual([
        ['groupToday', ['just-now', 'midnight']],
        ['groupYesterday', ['last-night']],
        ['groupWeek', ['week']],
    ]);
});

test('ASST-B09: what is older than seven days is earlier', () => {
    expect(groupThreads([thread('old', new Date(2026, 11, 21, 23, 59))], now)[0]?.key).toBe('groupEarlier');
});
