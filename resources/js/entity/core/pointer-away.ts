// Popups that render in a portal (pickers, dialogs) close themselves before the record does.
const POPUPS = '[data-base-ui-portal], [role=dialog], [role=alertdialog], [role=listbox]';

/** Whether Esc pressed at `target` belongs to a popup that closes itself first. */
export function insidePopup(target: EventTarget | null): boolean {
    return target instanceof Element && target.closest(POPUPS) !== null;
}
