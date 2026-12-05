import { describe, expect, it } from 'vite-plus/test';

import { insertMention, mentionAt, mentionSpans, mentionable, roomed, unroomed } from './mentions';

const person = (full_name: string) => ({ id: full_name, full_name, color_hue: null, initials: null });

describe('mentions', () => {
    it('NOTES-B08: an @ opens a mention with the text after it, on its own line only', () => {
        expect(mentionAt('Met @Al', 7)).toEqual({ at: 4, query: 'Al' });
        expect(mentionAt('@', 1)).toEqual({ at: 0, query: '' });
        expect(mentionAt('حضر @سارة ال', 12)).toEqual({ at: 4, query: 'سارة ال' });
        expect(mentionAt('Met @Ali\nthen', 13)).toBeNull();
    });

    it('NOTES-B08: an @ inside a word, as in an address, opens nothing', () => {
        expect(mentionAt('ali@enan', 8)).toBeNull();
    });

    it('NOTES-B08: the list holds the people whose name has what was typed, eight at most', () => {
        const people = ['Ali', 'Ali Hassan', 'Sara', ...Array.from({ length: 9 }, (_, index) => `Guest ${index}`)].map(
            person,
        );

        expect(mentionable(people, 'ali').map((found) => found.full_name)).toEqual(['Ali', 'Ali Hassan']);
        expect(mentionable(people, '')).toHaveLength(8);
    });

    it('NOTES-B08: picking a person writes their whole name and leaves the caret after it', () => {
        expect(insertMention('Met @Al today', 4, 7, 'Ali Hassan')).toEqual({
            text: 'Met @Ali Hassan today',
            start: 16,
            end: 16,
        });
    });

    it('NOTES-B08: a pill covers a whole name, the longest one, and never part of a longer word', () => {
        expect(mentionSpans('Met @Ali Hassan and @Ali, not @Alice', ['Ali', 'Ali Hassan'])).toEqual([
            { start: 4, end: 15 },
            { start: 20, end: 24 },
        ]);
    });

    it('NOTES-B08: the field gives each mention room for its ×, and the note never keeps it', () => {
        const held = roomed('@Ali and @Ali Hassan.', ['Ali', 'Ali Hassan']);

        expect(held).toBe('@Ali\u2001 and @Ali Hassan\u2001.');
        expect(roomed(held, ['Ali', 'Ali Hassan'])).toBe(held);
        expect(unroomed(held)).toBe('@Ali and @Ali Hassan.');
    });
});
