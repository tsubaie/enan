import type { Edit } from './keys';

/** Someone a text can mention: what the list shows of them. */
export type Mentionable = { id: string; full_name: string; color_hue: number | null; initials: string | null };

/** NOTES-B08: how many people the list offers at once. */
export const MENTION_LIMIT = 8;

const letter = /[\p{L}\p{N}]/u;

/**
 * NOTES-B08: the mention being typed at the caret: the `@` on this line that opens it and the text
 * after it. An `@` inside a word, as in an address, opens nothing.
 */
export function mentionAt(text: string, caret: number): { at: number; query: string } | null {
    const line = text.slice(0, caret).split('\n').at(-1) ?? '';
    const offset = line.lastIndexOf('@');

    if (offset < 0 || letter.test(line[offset - 1] ?? '') || line.length - offset > 60) {
        return null;
    }

    return { at: caret - line.length + offset, query: line.slice(offset + 1) };
}

/** The people whose name holds what was typed, in the order they came. */
export function mentionable(people: Mentionable[], query: string) {
    const typed = query.trim().toLocaleLowerCase();

    return people.filter((person) => person.full_name.toLocaleLowerCase().includes(typed)).slice(0, MENTION_LIMIT);
}

/** The typed `@…` up to the caret becomes `@Name `, with the caret after it. */
export function insertMention(text: string, at: number, caret: number, name: string, tail = ' '): Edit {
    const mention = `@${name}${tail}`;
    const end = at + mention.length;

    return { text: text.slice(0, at) + mention + text.slice(caret).replace(/^ /u, ''), start: end, end };
}

/** NOTES-B08: where the text names one of these people after an `@`, the longest name winning. */
export function mentionSpans(text: string, names: string[]): { start: number; end: number }[] {
    const spans: { start: number; end: number }[] = [];
    let from = 0;

    for (let at = text.indexOf('@'); at >= 0; at = text.indexOf('@', Math.max(at + 1, from))) {
        const name = names
            .filter(
                (known) => known && text.startsWith(known, at + 1) && !letter.test(text[at + 1 + known.length] ?? ''),
            )
            .toSorted((first, second) => second.length - first.length)[0];

        if (name) {
            from = at + 1 + name.length;
            spans.push({ start: at, end: from });
        }
    }

    return spans;
}

/**
 * NOTES-B08: while a text is being written, a mention is followed by one wide blank that is not in
 * the note: the room its pill needs for the ×, which a text field cannot give a word otherwise.
 */
export const ROOM = '\u2001';

/** The note's text as the field holds it: every mention with its room. */
export function roomed(text: string, names: string[]) {
    return mentionSpans(text, names).reduceRight(
        (held, span) => (held[span.end] === ROOM ? held : held.slice(0, span.end) + ROOM + held.slice(span.end)),
        text,
    );
}

/** The field's text as the note keeps it. */
export const unroomed = (text: string) => text.replaceAll(ROOM, '');
