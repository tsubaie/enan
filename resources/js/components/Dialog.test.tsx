import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { Dialog, DialogContent, DialogTitle } from './Dialog';

// jsdom has no Touch, so a touch rides on a plain event.
function touch(target: Element, type: string, y?: number, x = 0) {
    fireEvent(
        target,
        Object.assign(new Event(type, { bubbles: true, cancelable: true }), {
            touches: y === undefined ? [] : [{ clientX: x, clientY: y }],
        }),
    );
}

function pull(target: Element, distance: number, sideways = 0) {
    touch(target, 'touchstart', 0);
    touch(target, 'touchmove', distance, sideways);
}

function More({ keep = false, sheet = true }: { keep?: boolean; sheet?: boolean }) {
    const [open, setOpen] = useState(false);

    return (
        <>
            <button type="button" onClick={() => setOpen(true)}>
                Open
            </button>
            <Dialog open={open} onOpenChange={(next) => setOpen(keep || next)}>
                <DialogContent sheet={sheet} closeLabel="Close">
                    <DialogTitle>More</DialogTitle>
                    <div data-testid="box">People</div>
                </DialogContent>
            </Dialog>
        </>
    );
}

const open = async () => {
    const opener = screen.getByRole('button', { name: 'Open' });

    opener.focus();
    fireEvent.click(opener);

    return screen.findByRole('dialog', { name: 'More' });
};

describe('DialogContent', () => {
    afterEach(() => {
        cleanup();
        vi.unstubAllGlobals();
    });

    it('EP-B59: a sheet pulled down far enough closes, and focus goes back to what opened it', async () => {
        render(<More />);
        const sheet = await open();

        pull(sheet, 300);
        expect(sheet.style.translate).toBe('0px 300px');
        touch(sheet, 'touchend');

        await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
        await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Open' })));
    });

    it('EP-B59: a sheet that may not close comes back to its place, and the page behind dims again', async () => {
        render(<More keep={true} />);
        const sheet = await open();
        const backdrop = document.querySelector<HTMLElement>('[data-slot="dialog-overlay"]')!;

        pull(sheet, 300);
        touch(sheet, 'touchend');
        expect(backdrop.style.opacity).toBe('0');

        await waitFor(() => expect(sheet.style.translate).toBe(''));
        expect(backdrop.style.opacity).toBe('');
        expect(screen.getByRole('dialog', { name: 'More' })).toBe(sheet);
    });

    it('EP-B59: what is scrolled inside, a sideways drag and a held text field do not pull the sheet', async () => {
        render(<More />);
        const sheet = await open();
        const box = screen.getByTestId('box');

        box.scrollTop = 40;
        pull(box, 300);
        expect(sheet.style.translate).toBe('');

        box.scrollTop = 0;
        pull(box, 60, 90);
        expect(sheet.style.translate).toBe('');

        const field = box.appendChild(document.createElement('input'));
        touch(field, 'touchstart', 0);
        await act(() => new Promise((done) => setTimeout(done, 450)));
        touch(field, 'touchmove', 300);
        expect(sheet.style.translate).toBe('');
    });

    it('EP-B59: a dialog that is not a sheet has no handle and is not pulled', async () => {
        render(<More sheet={false} />);
        const dialog = await open();

        pull(dialog, 300);

        expect(dialog.style.translate).toBe('');
        expect(document.querySelector('[data-slot="sheet-handle"]')).toBeNull();
    });

    it('EP-B59: from 1024 px, where the handle is not drawn, a sheet is not pulled', async () => {
        render(<More />);
        const sheet = await open();
        document.querySelector<HTMLElement>('[data-slot="sheet-handle"]')!.style.display = 'none';

        pull(sheet, 300);

        expect(sheet.style.translate).toBe('');
    });
});
