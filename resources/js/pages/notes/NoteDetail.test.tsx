import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { ToastHost } from '@/components/Toast';
import { renderWithMessages } from '@/testing/render';

vi.mock('@inertiajs/react', async () => ({
    Form: (await import('@/testing/inertia')).Form,
    Link: ({ href, children, ...rest }: { href: string; children?: React.ReactNode }) => (
        <a href={href} {...rest}>
            {children}
        </a>
    ),
    router: { reload: vi.fn() },
    usePage: () => ({ props: {} }),
}));

vi.mock('@/entity/adapter/useAction', () => ({
    SaveError: class SaveError extends Error {
        fields: Record<string, string> = {};
    },
    useAction: () => vi.fn().mockResolvedValue(undefined),
}));

vi.mock('@/entity/adapter/useFocus', () => ({
    useFocus: () => [false, vi.fn()] as const,
}));

import { NoteDetail } from './NoteDetail';
import type { NoteRecord } from './types';

afterEach(cleanup);

globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
};

const note: NoteRecord = {
    id: '0195c1f0-0000-7000-8000-00000000000a',
    revision: 1,
    title: 'Shared meeting',
    note_type: 'board_meeting',
    note_date: '2026-12-04',
    band: 'week',
    tags: ['board'],
    archived_at: null,
    open_tasks: 0,
    done_tasks: 0,
    content: 'Initial body @Noura',
    content_html: '<p>Initial body @Noura</p>',
    participants: [],
    tasks: [],
    created_at: '2026-12-01T08:00:00Z',
    updated_at: '2026-12-02T09:30:00Z',
    deleted_at: null,
    deleted_op_id: null,
    activity: [],
    can_edit: false,
    can_delete: false,
};

describe('NoteDetail', () => {
    it('ACCESS-B06 ACCESS-I07: a mentioned participant sees read-only metadata but can still edit content', () => {
        renderWithMessages(
            <ToastHost label="Notices" closeLabel="Close">
                <NoteDetail
                    note={note}
                    today="2026-12-05"
                    tags={['board']}
                    people={[]}
                    committees={[]}
                    api={{ save: () => {}, errors: {}, close: () => {}, settled: (run) => run(), revision: () => 1 }}
                />
            </ToastHost>,
        );

        expect(screen.getByRole('heading', { level: 2, name: 'Shared meeting' })).toBeTruthy();
        expect(screen.queryByRole('textbox', { name: 'Title' })).toBeNull();
        expect(screen.getByRole<HTMLFieldSetElement>('group').disabled).toBe(true);
        // Content editor sits outside the disabled metadata fieldset and opens on click.
        fireEvent.click(screen.getByText('Initial body @Noura'));
        const content = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Content' });
        expect(content.disabled).toBe(false);
        expect(content.readOnly).toBe(false);
    });
});
