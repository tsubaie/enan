import { afterEach, describe, expect, it } from 'vite-plus/test';

import { insidePopup } from './pointer-away';

const at = (selector: string) => document.querySelector(selector);

afterEach(() => {
    document.body.innerHTML = '';
});

describe('pointer-away', () => {
    it('leaves Esc to an open popup', () => {
        document.body.innerHTML = `
            <aside class="entity-detail"><h2 id="heading">Record</h2></aside>
            <div data-base-ui-portal=""><div role="listbox"><div id="option" role="option">One</div></div></div>`;

        expect(insidePopup(at('#option'))).toBe(true);
        expect(insidePopup(at('#heading'))).toBe(false);
    });
});
