import { fireEvent, renderHook } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { dismisses, useSheetDismiss } from './use-sheet-dismiss';

describe('dismisses', () => {
    it('EP-B08: a pull past a fifth of the screen sends the sheet down', () => {
        expect(dismisses(170, 900, 800)).toBe(true);
        expect(dismisses(150, 900, 800)).toBe(false);
    });

    it('EP-B08: a short, fast flick dismisses too', () => {
        expect(dismisses(60, 80, 800)).toBe(true);
        expect(dismisses(60, 400, 800)).toBe(false);
    });

    it('EP-B59: a press that slipped a few pixels does not', () => {
        expect(dismisses(8, 6, 800)).toBe(false);
    });
});

describe('useSheetDismiss', () => {
    afterEach(() => {
        vi.useRealTimers();
        vi.unstubAllGlobals();
        document.body.replaceChildren();
    });

    // jsdom has no Touch, so a touch rides on a plain event.
    const touch = (sheet: HTMLElement, type: string, y?: number) =>
        fireEvent(
            sheet,
            Object.assign(new Event(type, { bubbles: true, cancelable: true }), {
                touches: y === undefined ? [] : [{ clientY: y }],
            }),
        );

    it('EP-B08: under reduced motion a dismissal fades in place, and a record kept open fades back without moving', () => {
        vi.useFakeTimers();
        vi.stubGlobal('matchMedia', vi.fn().mockReturnValue({ matches: true }));
        const sheet = document.body.appendChild(document.createElement('div'));
        // The unsaved-changes guard keeps the record open, so the sheet stays mounted.
        const close = vi.fn<() => void>();

        renderHook(() => useSheetDismiss({ current: sheet }, { key: 'a', phone: true, close }));

        touch(sheet, 'touchstart', 0);
        touch(sheet, 'touchmove', 300);
        touch(sheet, 'touchend');

        expect(sheet.style.opacity).toBe('0');
        expect(sheet.style.translate).toBe('0px 300px');

        vi.runAllTimers();

        expect(close).toHaveBeenCalledOnce();
        expect(sheet.style.opacity).toBe('');
        expect(sheet.style.translate).toBe('');
    });

    it('EP-B08: under reduced motion a dismissal the guard allows closes the sheet and leaves it faded', () => {
        vi.useFakeTimers();
        vi.stubGlobal('matchMedia', vi.fn().mockReturnValue({ matches: true }));
        const sheet = document.body.appendChild(document.createElement('div'));
        const close = vi.fn<() => void>(() => sheet.remove());

        renderHook(() => useSheetDismiss({ current: sheet }, { key: 'a', phone: true, close }));

        touch(sheet, 'touchstart', 0);
        touch(sheet, 'touchmove', 300);
        touch(sheet, 'touchend');
        vi.runAllTimers();

        expect(close).toHaveBeenCalledOnce();
        expect(sheet.isConnected).toBe(false);
        // Nothing is put back on a sheet that is gone.
        expect(sheet.style.opacity).toBe('0');
    });

    it('EP-B08: under reduced motion a short pull settles back at once, without a transition', () => {
        vi.useFakeTimers();
        vi.stubGlobal('matchMedia', vi.fn().mockReturnValue({ matches: true }));
        const sheet = document.body.appendChild(document.createElement('div'));
        const close = vi.fn<() => void>();

        renderHook(() => useSheetDismiss({ current: sheet }, { key: 'a', phone: true, close }));

        touch(sheet, 'touchstart', 0);
        vi.setSystemTime(Date.now() + 2000);
        touch(sheet, 'touchmove', 30);
        touch(sheet, 'touchend');

        expect(sheet.style.transition).toBe('none');
        expect(sheet.style.translate).toBe('');

        vi.runAllTimers();

        expect(close).not.toHaveBeenCalled();
        expect(sheet.style.transition).toBe('');
    });
});
