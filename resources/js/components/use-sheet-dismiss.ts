import { useEffect, type RefObject } from 'react';

import { still } from '@/entity/core/use-slide';

// Ported from Enan's useSheetDismiss (EP-B08, EP-B59): below 1024 px a record, a menu or a filter is
// a sheet risen from the bottom, and it goes back down the way iOS sheets do, pulled with a finger once its content is
// scrolled to the top. A pull past a fifth of the screen, or a flick, dismisses it; less settles
// back.
const DISMISS_SHARE = 0.2;
const FLICK = 0.6; // px per ms
const FLICK_PX = 24; // less is a press that slipped
const EXIT_MS = 220;
const HOLD_MS = 400;

// The dimmed page behind clears as its sheet goes down.
function dim(sheet: HTMLElement, opacity: string, ms = 0) {
    const backdrop = sheet.parentElement?.querySelector<HTMLElement>(
        ':scope > :is([data-slot="dialog-overlay"], .entity-backdrop)',
    );

    if (backdrop) {
        backdrop.style.transition = ms ? `opacity ${ms}ms var(--ease-rise)` : 'none';
        backdrop.style.opacity = opacity;
    }
}

// Under reduced motion the sheet jumps to its place, and still closes or settles.
function settle(sheet: HTMLElement, to: string, done?: () => void) {
    const ms = still() ? 0 : EXIT_MS;
    sheet.style.transition = ms ? `translate ${ms}ms var(--ease-rise)` : 'none';
    sheet.style.translate = to;
    dim(sheet, to && '0', ms);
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
    dim(sheet, to, EXIT_MS);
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
            // A dialog that has closed may still be on its way out of the page.
            if (sheet.isConnected && !sheet.hasAttribute('data-closed')) {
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
    return pulled > screen * DISMISS_SHARE || (pulled > FLICK_PX && pulled / Math.max(1, elapsed) > FLICK);
}

// What the finger is on may want the gesture itself: a box scrolled away from its top, or a handle
// that is dragged.
function taken(target: Element, sheet: HTMLElement) {
    for (let element: Element | null = target; element; element = element.parentElement) {
        if (element.scrollTop > 0 || getComputedStyle(element).touchAction === 'none') {
            return true;
        }

        if (element === sheet) {
            return false;
        }
    }

    return false;
}

// Text is selected, or its caret moved, by holding a finger on it and then dragging.
function editing(target: Element, held: number) {
    return (
        getSelection()?.type === 'Range' ||
        (held > HOLD_MS && target.closest('input, textarea, [contenteditable]') !== null)
    );
}

// Native listeners: a pull has to cancel the scroll it would otherwise start, and React's touch
// handlers are passive. Returns the cleanup.
function follow(sheet: HTMLElement, pullable: () => boolean, dismiss: () => void) {
    let start: { x: number; y: number; at: number } | null = null;
    let pulled = 0;

    const down = (event: TouchEvent) => {
        const touch = event.touches.length === 1 && pullable() ? event.touches[0] : undefined;

        start = touch ? { x: touch.clientX, y: touch.clientY, at: event.timeStamp } : null;
        pulled = 0;
    };
    const move = (event: TouchEvent) => {
        const touch = event.touches[0];

        if (!start || !touch) {
            return;
        }

        const delta = touch.clientY - start.y;

        // Only a downward pull from the top of the content moves the sheet; anything else scrolls.
        const target = event.target as Element;

        if (
            pulled === 0 &&
            (delta <= 0 ||
                Math.abs(touch.clientX - start.x) > delta ||
                taken(target, sheet) ||
                editing(target, event.timeStamp - start.at))
        ) {
            start = null;

            return;
        }

        event.preventDefault();
        pulled = Math.max(0, delta);
        sheet.style.transition = 'none';
        sheet.style.translate = `0 ${pulled}px`;
        dim(sheet, String(1 - Math.min(1, pulled / Math.max(1, sheet.offsetHeight))));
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
    options: { key: string | null; phone: boolean | (() => boolean); close: () => void },
) {
    const { key, phone, close } = options;

    useEffect(() => {
        const element = sheet.current;

        if (!key || !phone || !element) {
            return;
        }

        return follow(
            element,
            () => typeof phone === 'boolean' || phone(),
            () => send(element, close),
        );
        // `close` is read when the pull ends; a new one each render must not re-attach the listeners.
        // oxlint-disable-next-line react-hooks/exhaustive-deps
    }, [sheet, key, Boolean(phone)]);
}
