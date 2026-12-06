import { expect, test } from 'vite-plus/test';

import { attentionOf, type Summary } from './summary';

const calm: Summary = {
    members: { active: 2, admins: 1 },
    ai: { source: 'none', connection: { state: 'untested', checked_at: null, error: null } },
    last_backup: '2026-12-01T00:00:00Z',
    failed_jobs: 0,
    active_jobs: 0,
    last_change: null,
};

const now = Date.parse('2026-12-02T12:00:00Z');

test('ADMIN-B39: nothing is raised when nothing needs the administrator', () => {
    expect(attentionOf(calm, now)).toEqual([]);
});

test('ADMIN-B39: a last backup older than two days is raised', () => {
    expect(attentionOf(calm, Date.parse('2026-12-03T00:00:00Z'))).toEqual([]);
    expect(attentionOf(calm, Date.parse('2026-12-03T00:00:01Z'))).toEqual(['staleBackup']);
});

test('ADMIN-B39: failed jobs, no backup and a failed AI test are raised', () => {
    const failed = { state: 'failed', checked_at: null, error: 'invalid_key' } as const;

    expect(
        attentionOf({ ...calm, failed_jobs: 2, last_backup: null, ai: { source: 'saved', connection: failed } }, now),
    ).toEqual(['failedJobs', 'noBackup', 'aiFailed']);
});

test('ADMIN-B39: a workspace that never set AI up is not raised', () => {
    const failed = { state: 'failed', checked_at: null, error: 'invalid_key' } as const;

    expect(attentionOf({ ...calm, ai: { source: 'none', connection: failed } }, now)).toEqual([]);
});
