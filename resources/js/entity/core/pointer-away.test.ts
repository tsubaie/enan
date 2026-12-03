import { afterEach, describe, expect, it } from 'vite-plus/test';

import { insidePopup, pressedAway } from './pointer-away';

function surface(): HTMLElement {
    document.body.innerHTML = `
        <section id="surface">
            <div id="ground"><button data-row-id="a"><span id="row-text">Row</span></button><p id="text">Text</p></div>
            <aside class="entity-detail"><h2 id="heading">Record</h2></aside>
        </section>
        <div data-base-ui-portal=""><div role="listbox"><div id="option" role="option">One</div></div></div>`;

    return document.querySelector<HTMLElement>('#surface')!;
}

const at = (selector: string) => document.querySelector(selector);

afterEach(() => {
    document.body.innerHTML = '';
});

describe('pointer-away', () => {
    it('EP-B43: a press on the ground outside the record closes it', () => {
        const root = surface();

        expect(pressedAway(root, at('#ground'))).toBe(true);
        expect(pressedAway(root, at('#text'))).toBe(true);
        expect(pressedAway(root, document.body)).toBe(true);
    });

    it('EP-B43: a press inside the record, on a control, or in a popup does not', () => {
        const root = surface();

        expect(pressedAway(root, at('#heading'))).toBe(false);
        expect(pressedAway(root, at('#row-text'))).toBe(false);
        expect(pressedAway(root, at('#option'))).toBe(false);
    });

    it('does nothing while no record is open', () => {
        const root = surface();

        root.querySelector('aside')?.remove();

        expect(pressedAway(root, at('#ground'))).toBe(false);
    });

    it('leaves Esc to an open popup', () => {
        surface();

        expect(insidePopup(at('#option'))).toBe(true);
        expect(insidePopup(at('#heading'))).toBe(false);
    });
});
