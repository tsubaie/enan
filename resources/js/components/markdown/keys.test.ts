import { describe, expect, it } from 'vite-plus/test';

import {
    continueList,
    editForKey,
    insertDivider,
    linkSelection,
    pasteLink,
    settle,
    shiftList,
    toggleHeading,
    toggleLines,
} from './keys';

const key = (name: string, mod = false, shift = false) => ({ key: name, mod, shift });

describe('writing keys', () => {
    it('NOTES-B23: Enter starts the next item, advances a number, and unchecks a box', () => {
        expect(continueList('- one', 5, 5)?.text).toBe('- one\n- ');
        expect(continueList('2. two', 6, 6)?.text).toBe('2. two\n3. ');
        expect(continueList('- [x] done', 10, 10)?.text).toBe('- [x] done\n- [ ] ');
        // On an item that is only its marker, Enter ends the list.
        expect(continueList('- one\n- ', 8, 8)).toEqual({ text: '- one\n', start: 6, end: 6 });
        expect(continueList('plain', 5, 5)).toBeNull();
        expect(editForKey('- one', 5, 5, key('Enter', false, true))).toBeNull();
    });

    it('NOTES-B23: a note saved on an empty item keeps the gap that makes it one, and loses only the spaces around it', () => {
        expect(settle('Agenda\n- ')).toBe('Agenda\n- ');
        expect(settle('Agenda\n- [ ]   \n\n')).toBe('Agenda\n- [ ] ');
        expect(settle('  1. \t')).toBe('1. ');
        // Typed without its gap, a lone "-" is what was written.
        expect(settle('Agenda\n-')).toBe('Agenda\n-');
        expect(settle('\n\n- one  \n\n')).toBe('- one');
        expect(settle('  \n ')).toBe('');
        expect(settle('مرحبا\n- ')).toBe('مرحبا\n- ');
    });

    it('NOTES-B23: Tab nests a list line, Shift+Tab takes it back, and off a list Tab keeps its meaning', () => {
        expect(shiftList('- one\n- two', 8, 8, false)?.text).toBe('- one\n  - two');
        expect(shiftList('- one\n  - two', 10, 10, true)?.text).toBe('- one\n- two');
        expect(editForKey('plain', 2, 2, key('Tab'))).toBeNull();
    });

    it('NOTES-B23: the modifier with B, I and K wraps, unwraps and links', () => {
        expect(editForKey('a word', 2, 6, key('b', true))).toEqual({ text: 'a **word**', start: 4, end: 8 });
        expect(editForKey('a **word**', 4, 8, key('B', true))?.text).toBe('a word');
        expect(editForKey('a word', 2, 6, key('i', true))?.text).toBe('a *word*');
        expect(linkSelection('see docs', 4, 8)).toEqual({ text: 'see [docs]()', start: 11, end: 11 });
        expect(linkSelection('https://enan.test', 0, 17).text).toBe('[](https://enan.test)');
    });

    it('NOTES-B23: an address pasted over a selection links it', () => {
        expect(pasteLink('see docs', 4, 8, ' https://enan.test ')?.text).toBe('see [docs](https://enan.test)');
        expect(pasteLink('see docs', 4, 4, 'https://enan.test')).toBeNull();
        expect(pasteLink('see docs', 4, 8, 'not an address')).toBeNull();
    });

    it('NOTES-B28: the toolbar turns lines into a list or a heading, and back', () => {
        expect(toggleLines('one\ntwo', 0, 7, 'checklist').text).toBe('- [ ] one\n- [ ] two');
        expect(toggleLines('- [ ] one\n- [ ] two', 0, 19, 'checklist').text).toBe('one\ntwo');
        expect(toggleLines('- [ ] one', 0, 9, 'bullet').text).toBe('- one');
        // With nothing selected: an empty line takes the marker, and the caret waits after it.
        expect(toggleLines('one\n', 4, 4, 'checklist')).toEqual({ text: 'one\n- [ ] ', start: 10, end: 10 });
        expect(toggleLines('one', 1, 1, 'bullet')).toEqual({ text: '- one', start: 5, end: 5 });
        expect(toggleHeading('- one', 0, 5, 2).text).toBe('## one');
        expect(toggleHeading('## one', 0, 6, 2).text).toBe('one');
    });

    it('NOTES-B28: a divider goes on its own line under a blank one, and the caret after it', () => {
        expect(insertDivider('one\ntwo', 1, 1)).toEqual({ text: 'one\n\n---\ntwo', start: 9, end: 9 });
        expect(insertDivider('one\n', 4, 4)).toEqual({ text: 'one\n\n---\n', start: 9, end: 9 });
        expect(insertDivider('', 0, 0).text).toBe('---\n');
    });

    it('NOTES-B23: Ctrl+Shift+L makes the line a task, on any keyboard layout', () => {
        expect(editForKey('one', 1, 1, { key: 'م', code: 'KeyL', mod: true, shift: true })?.text).toBe('- [ ] one');
        expect(editForKey('one', 0, 3, { key: 'لا', code: 'KeyB', mod: true, shift: false })?.text).toBe('**one**');
    });
});
