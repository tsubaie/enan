import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { NoteWindow } from './NoteWindow';

// jsdom lays nothing out, so it has no sizes to watch.
vi.stubGlobal(
    'ResizeObserver',
    class {
        observe() {}
        disconnect() {}
    },
);

afterEach(cleanup);

const mount = (maximized: boolean) => {
    const change = vi.fn<(maximized: boolean) => void>();

    renderWithMessages(
        <NoteWindow title="Board prep" maximized={maximized} onMaximizedChange={change}>
            {(expanded) => <p>{expanded ? 'reading' : 'preview'}</p>}
        </NoteWindow>,
    );

    return change;
};

describe('NoteWindow', () => {
    it('in the record it frames the content under a bar whose green light maximizes it', () => {
        const change = mount(false);

        expect(screen.getByText('preview')).toBeTruthy();
        expect(screen.getByText('Board prep')).toBeTruthy();
        // Only the green light does something here, so only it is a control.
        expect(screen.getAllByRole('button')).toHaveLength(1);

        fireEvent.click(screen.getByRole('button', { name: 'Expand' }));

        expect(change).toHaveBeenCalledExactlyOnceWith(true);
    });

    it('NOTES-B28: maximized, the same window is a dialog headed by the title, and the record says where it went', () => {
        const change = mount(true);
        const dialog = screen.getByRole('dialog', { name: 'Board prep' });

        expect(dialog.textContent).toContain('reading');
        expect(screen.queryByText('preview')).toBeNull();
        expect(screen.getByText('Open in the expanded view.')).toBeTruthy();

        // Yellow is the announced way back; red does the same for the pointer.
        fireEvent.click(screen.getByRole('button', { name: 'Exit expanded view' }));
        fireEvent.click(screen.getAllByTitle('Exit expanded view')[0]!);

        expect(change.mock.calls).toEqual([[false], [false]]);
        expect(screen.queryByRole('button', { name: 'Expand' })).toBeNull();
    });

    it('NOTES-B28: Esc closes the window', () => {
        const change = mount(true);

        fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });

        expect(change.mock.calls[0]?.[0]).toBe(false);
    });

    it('the last lines fade only while there is more below', () => {
        mount(false);

        const body = document.querySelector<HTMLElement>('.note-window-body')!;

        expect(body.dataset.more).toBeUndefined();

        Object.defineProperties(body, { scrollHeight: { value: 900 }, clientHeight: { value: 300 } });
        fireEvent.scroll(body);

        expect(body.dataset.more).toBe('true');
    });
});
