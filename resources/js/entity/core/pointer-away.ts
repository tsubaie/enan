// Ported from Enan's use-pointer-away (EP-B43): from 1024 px the record is a slide-over in front of
// the page, and a press on the page's ground anywhere outside it closes it exactly as Esc does. A
// press on a control (a row, a link, a button, a field) does only what that control does. Popups
// that render in a portal (pickers, dialogs, toasts) and the panel itself are left alone.
const CONTROLS =
    'a, button, input, textarea, select, summary, label, [role=button], [role=combobox], [role=option], [role=menuitem], [role=tab], [role=checkbox], [role=radio], [role=switch]';
const POPUPS = '[data-base-ui-portal], [role=dialog], [role=alertdialog], [role=listbox]';
const LEFT_ALONE = `[data-row-id], ${POPUPS}, [role=alert], [role=status], ${CONTROLS}`;

/** Whether a press at `target` is on the page's ground, outside the open panel. */
export function pressedAway(surface: HTMLElement | null, target: EventTarget | null): boolean {
    if (!surface || !(target instanceof Element)) {
        return false;
    }

    const panel = surface.querySelector('aside.entity-detail');

    if (!panel || panel.contains(target)) {
        return false;
    }

    return !target.closest(LEFT_ALONE);
}

/** Whether Esc pressed at `target` belongs to a popup that closes itself first. */
export function insidePopup(target: EventTarget | null): boolean {
    return target instanceof Element && target.closest(POPUPS) !== null;
}
