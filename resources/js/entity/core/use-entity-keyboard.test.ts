import { describe, expect, it } from 'vite-plus/test';

import { keyAction } from './use-entity-keyboard';

const press = (key: string, target: Element = document.body, extra: Partial<KeyboardEvent> = {}) => ({
    key,
    ctrlKey: false,
    metaKey: false,
    altKey: false,
    defaultPrevented: false,
    target,
    ...extra,
});

function element(html: string): Element {
    const holder = document.createElement('div');

    holder.innerHTML = html;

    return holder.firstElementChild as Element;
}

const list = { panel: false, narrowed: false, inside: true };

describe('entity keyboard', () => {
    it('EP-B06: arrows and j/k move row focus, and n opens create', () => {
        expect(keyAction(press('ArrowDown'), list)).toBe('next');
        expect(keyAction(press('j'), list)).toBe('next');
        expect(keyAction(press('ArrowUp'), list)).toBe('previous');
        expect(keyAction(press('k'), list)).toBe('previous');
        expect(keyAction(press('n'), list)).toBe('create');
        expect(keyAction(press('z'), list)).toBeNull();
    });

    it('EP-B06: with a record open the rows do not move, and Esc closes it', () => {
        const open = { ...list, panel: true };

        expect(keyAction(press('j'), open)).toBeNull();
        expect(keyAction(press('Escape'), open)).toBe('close');
        // Focus sits on the body while the record loads, outside the surface, and Esc still closes.
        expect(keyAction(press('Escape'), { ...open, inside: false })).toBe('close');
    });

    it('EP-B06: Esc with nothing open clears a narrowed list, from inside it only', () => {
        expect(keyAction(press('Escape'), { ...list, narrowed: true })).toBe('clear');
        expect(keyAction(press('Escape'), { ...list, narrowed: true, inside: false })).toBeNull();
        expect(keyAction(press('Escape'), list)).toBeNull();
    });

    it('EP-B06: shortcuts are off inside fields, except Esc, which leaves the field first', () => {
        const input = element('<input />');

        expect(keyAction(press('n', input), list)).toBeNull();
        expect(keyAction(press('j', input), list)).toBeNull();
        expect(keyAction(press('Escape', input), { ...list, panel: true })).toBe('leave-field');
        expect(keyAction(press('n', element('<button role="combobox"></button>')), list)).toBeNull();
    });

    it('EP-B06: dialogs, open pickers and modified keys are left alone', () => {
        const inDialog = element('<div role="dialog"><button></button></div>').firstElementChild as Element;
        const open = { ...list, panel: true };

        expect(keyAction(press('Escape', inDialog), open)).toBeNull();
        expect(keyAction(press('n', inDialog), list)).toBeNull();
        expect(keyAction(press('Escape', element('<button aria-expanded="true"></button>')), open)).toBeNull();
        expect(keyAction(press('n', document.body, { metaKey: true }), list)).toBeNull();
        expect(keyAction(press('Escape', document.body, { defaultPrevented: true }), open)).toBeNull();
    });
});
