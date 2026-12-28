import { expect, test } from 'vite-plus/test';

import { dayIn, spanOf, wordsOf } from './audit';

test('ADMIN-B73: a span names its first and last day', () => {
    expect(spanOf('any', '2026-03-10', [null, null])).toEqual([null, null]);
    expect(spanOf('days7', '2026-03-10', [null, null])).toEqual(['2026-03-04', '2026-03-10']);
    expect(spanOf('this_month', '2026-03-10', [null, null])).toEqual(['2026-03-01', '2026-03-10']);
    expect(spanOf('last_month', '2026-03-10', [null, null])).toEqual(['2026-02-01', '2026-02-28']);
    expect(spanOf('custom', '2026-03-10', ['2026-01-01', null])).toEqual(['2026-01-01', null]);
});

test("ADMIN-B43: an action is said in the catalog's words", () => {
    expect(wordsOf('task.completion_undone')).toMatchObject({ actionKey: 'undo_complete', entityKey: 'task' });
    expect(wordsOf('mail_settings.saved')).toMatchObject({ actionKey: 'mail_settings_save' });
    expect(wordsOf('google_settings.saved')).toMatchObject({
        actionKey: 'google_settings_save',
        entityKey: 'google_settings',
    });
    expect(wordsOf('google_settings.removed')).toMatchObject({
        actionKey: 'google_settings_remove',
        entityKey: 'google_settings',
    });
    expect(wordsOf('job.retried')).toMatchObject({ actionKey: 'retry', entityKey: 'jobs' });
    expect(wordsOf('user.two_factor_enabled')).toMatchObject({ actionKey: 'two_factor_enable', entityKey: 'user' });
    expect(wordsOf('user.two_factor_disabled')).toMatchObject({ actionKey: 'two_factor_disable', entityKey: 'user' });
    expect(wordsOf('user.two_factor_recovery_codes_regenerated')).toMatchObject({
        actionKey: 'two_factor_regenerate',
        entityKey: 'user',
    });
    expect(wordsOf('task.promoted')).toMatchObject({ actionKey: null, verb: 'promoted' });
});

test('ADMIN-B43: an entry falls on the day it is where the office works', () => {
    expect(dayIn('Asia/Riyadh', '2026-03-10T22:30:00Z')).toBe('2026-03-11');
    expect(dayIn('UTC', '2026-03-10T22:30:00Z')).toBe('2026-03-10');
});
