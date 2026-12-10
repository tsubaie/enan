import { useEffect, type RefObject } from 'react';

import { still } from './use-slide';

// Ported from Enan's useSheetDismiss (EP-B08): below 1024 px a record is a sheet risen from the
// bottom, and it goes back down the way iOS sheets do, pulled with a finger once its content is
// scrolled to the top. A pull past a fifth of the screen, or a flick, dismisses it; less settles
// back.
const DISMISS_SHARE = 0.2;
const FLICK = 0.6; // px per ms
const EXIT_MS = 220;

// Under reduced motion the sheet jumps to its place, and still closes or settles.
function settle(sheet: HTMLElement, to: string, done?: () => void) {
    const ms = still() ? 0 : EXIT_MS;
    sheet.style.transition = ms ? `translate ${ms}ms var(--ease-rise)` : 'none';
    sheet.style.translate = to;
    window.setTimeout(() => {
        sheet.style.transition = '';
        done?.();
    }, ms);
}

// Under reduced motion a dismissal fades the sheet where it is instead of sending it down. It takes
// the exit's time, not `--duration-micro`, which reduced motion sets to 0.
function fade(sheet: HTMLElement, to: string, done?: () => void) {
    sheet.style.transition = `opacity ${EXIT_MS}ms var(--ease-rise)`;
    sheet.style.opacity = to;
    window.setTimeout(() => {
        sheet.style.transition = '';
        done?.();
    }, EXIT_MS);
}

// Sends the sheet down (or fades it), then closes. A guard that keeps the record open (unsaved
// changes) leaves the sheet mounted, so it comes back the way it left, never from off-screen.
function send(sheet: HTMLElement, close: () => void) {
    const quiet = still();
    const closed = () => {
        close();
        window.setTimeout(() => {
            if (sheet.isConnected) {
                if (quiet) {
                    // Back from where the finger left it, while it cannot be seen.
                    sheet.style.translate = '';
                    fade(sheet, '');
                } else {
                    settle(sheet, '');
                }
            }
        }, 0);
    };

    if (quiet) {
        fade(sheet, '0', closed);
    } else {
        settle(sheet, '0 100%', closed);
    }
}

/** Whether a pull that ended `pulled` px down after `elapsed` ms dismisses the sheet. */
export function dismisses(pulled: number, elapsed: number, screen: number): boolean {
    return pulled > screen * DISMISS_SHARE || pulled / Math.max(1, elapsed) > FLICK;
}

// Native listeners: a pull has to cancel the scroll it would otherwise start, and React's touch
// handlers are passive. Returns the cleanup.
function follow(sheet: HTMLElement, dismiss: () => void) {
    let start: { y: number; at: number } | null = null;
    let pulled = 0;

    const down = (event: TouchEvent) => {
        const touch = event.touches[0];

        start = touch ? { y: touch.clientY, at: event.timeStamp } : null;
        pulled = 0;
    };
    const move = (event: TouchEvent) => {
        const touch = event.touches[0];

        if (!start || !touch) {
            return;
        }

        const delta = touch.clientY - start.y;

        // Only a downward pull from the top of the content moves the sheet; anything else scrolls.
        // A record scrolls in its own box under the bar; a create form scrolls the sheet itself.
        const scroller = (event.target as Element).closest('[data-panel-scroll]') ?? sheet;

        if (pulled === 0 && (delta <= 0 || scroller.scrollTop > 0)) {
            start = null;

            return;
        }

        event.preventDefault();
        pulled = Math.max(0, delta);
        sheet.style.transition = 'none';
        sheet.style.translate = `0 ${pulled}px`;
    };
    const up = (event: TouchEvent) => {
        if (!start || pulled === 0) {
            return;
        }

        const elapsed = event.timeStamp - start.at;

        start = null;

        if (dismisses(pulled, elapsed, window.innerHeight)) {
            dismiss();
        } else {
            settle(sheet, '');
        }
    };

    sheet.addEventListener('touchstart', down, { passive: true });
    sheet.addEventListener('touchmove', move, { passive: false });
    sheet.addEventListener('touchend', up);
    sheet.addEventListener('touchcancel', up);

    return () => {
        sheet.removeEventListener('touchstart', down);
        sheet.removeEventListener('touchmove', move);
        sheet.removeEventListener('touchend', up);
        sheet.removeEventListener('touchcancel', up);
    };
}

/** `key` names what the sheet shows, so the listeners follow the element that shows it. */
export function useSheetDismiss(
    sheet: RefObject<HTMLElement | null>,
    options: { key: string | null; phone: boolean; close: () => void },
) {
    const { key, phone, close } = options;

    useEffect(() => {
        const element = sheet.current;

        if (!key || !phone || !element) {
            return;
        }

        return follow(element, () => send(element, close));
        // `close` is read when the pull ends; a new one each render must not re-attach the listeners.
        // oxlint-disable-next-line react-hooks/exhaustive-deps
    }, [sheet, key, phone]);
}
