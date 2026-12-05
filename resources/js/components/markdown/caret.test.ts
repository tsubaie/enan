import { afterEach, describe, expect, it } from 'vite-plus/test';

import { caretAt } from './caret';

afterEach(() => {
    document.body.innerHTML = '';
});

const at = (anchorNode: Node | null, anchorOffset: number) => ({ anchorNode, anchorOffset }) as unknown as Selection;

const source = '# 🙂 عنوان\n\nfirst **bold** tail';

describe('caretAt', () => {
    it('NOTES-B25: a click on a run of text lands in the same letters of the source', () => {
        document.body.innerHTML =
            '<p data-sourcepos="3:1-3:19">first <strong data-sourcepos="3:7-3:14">bold</strong> tail</p>';

        const tail = document.querySelector('p')!.lastChild!;
        const bold = document.querySelector('strong')!;

        expect(caretAt(source, document.querySelector('p')!, at(tail, 2))).toBe(source.indexOf(' tail') + 2);
        expect(caretAt(source, bold, at(bold.firstChild, 1))).toBe(source.indexOf('bold') + 1);
    });

    it('NOTES-B25: letters are counted as the server counts them, so an emoji before the place does not shift it', () => {
        document.body.innerHTML = '<h1 data-sourcepos="1:1-1:9">x</h1>';

        // No run of text to find: the end of the block.
        expect(caretAt(source, document.querySelector('h1')!, null)).toBe('# 🙂 عنوان'.length);
    });

    it('a click on nothing rendered names no place', () => {
        document.body.innerHTML = '<div id="bare"></div>';

        expect(caretAt(source, document.querySelector('#bare')!, null)).toBeNull();
    });
});
