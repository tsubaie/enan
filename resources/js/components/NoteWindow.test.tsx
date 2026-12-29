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

        // The stylesheet shows one of the two: a phone's back button, or the lights, of which yellow is
        // the announced way back and red does the same for the pointer.
        const [back, yellow, ...others] = screen.getAllByRole('button', { name: 'Exit expanded view' });

        expect(others).toEqual([]);
        fireEvent.click(back!);
        fireEvent.click(yellow!);
        fireEvent.click(screen.getAllByTitle('Exit expanded view')[0]!);

        expect(change.mock.calls).toEqual([[false], [false], [false]]);
        expect(screen.queryByRole('button', { name: 'Expand' })).toBeNull();
    });

    it('NOTES-B28: Esc closes the window', () => {
        const change = mount(true);

        fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });

        expect(change.mock.calls[0]?.[0]).toBe(false);
    });

    it('NOTES-B28: maximized, it follows the part of the page a phone keyboard leaves on show', () => {
        const view = Object.assign(new EventTarget(), { offsetTop: 0, height: 800, scale: 1 });
        const { style } = document.documentElement;

        vi.stubGlobal('visualViewport', view);

        try {
            mount(true);
            expect(style.getPropertyValue('--visible-height')).toBe('800px');

            Object.assign(view, { offsetTop: 120, height: 460 });
            view.dispatchEvent(new Event('resize'));
            expect(style.getPropertyValue('--visible-top')).toBe('120px');
            expect(style.getPropertyValue('--visible-height')).toBe('460px');

            // Zooming in is looking closer, not a smaller screen.
            Object.assign(view, { height: 200, scale: 2 });
            view.dispatchEvent(new Event('resize'));
            expect(style.getPropertyValue('--visible-height')).toBe('');

            Object.assign(view, { height: 800, scale: 1 });
            view.dispatchEvent(new Event('resize'));
            cleanup();
            expect(style.getPropertyValue('--visible-height')).toBe('');
        } finally {
            vi.stubGlobal('visualViewport', undefined);
        }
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
