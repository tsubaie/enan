import { expect, test } from 'vite-plus/test';

import { adminPageOf, adminSections } from './admin-sections';

test('ADMIN-B40: the pages are grouped as Workspace, Work and strategy, and Maintenance', () => {
    expect(adminSections.map((section) => section.pages.map((entry) => entry.page))).toEqual([
        ['settings', 'users', 'signin', 'mail', 'notifications', 'connector', 'ai', 'assistant'],
        ['tasks', 'notes', 'objectives'],
        ['backups', 'updates', 'jobs', 'audit'],
    ]);
});

test('ADMIN-B40: a path names its page, and the overview names none', () => {
    expect(adminPageOf('/admin')).toBeNull();
    expect(adminPageOf('/admin/audit?kind=tasks')).toBe('audit');
    expect(adminPageOf('/admin/nowhere')).toBeNull();
});

test('AI-B21: a link into a part of a page is still that page', () => {
    expect(adminPageOf('/admin/ai#budget')).toBe(adminPageOf('/admin/ai'));
    expect(adminPageOf('/admin/ai#budget')).not.toBe(adminPageOf('/admin'));
});
