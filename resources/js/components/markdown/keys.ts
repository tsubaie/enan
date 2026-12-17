// Keystroke helpers for the markdown textarea (NOTES-B23). Each one is pure: the text and the
// selection go in, the edited text and selection come out, or null when the key should keep its
// default meaning. The editor applies the result to the textarea and reports the new text.
export type Edit = { text: string; start: number; end: number };
/** `code` names the physical key, so a shortcut is the same key on an Arabic layout. */
export type Key = { key: string; code?: string; mod: boolean; shift: boolean };
// A list marker: indent, bullet or number, the gap after it, and an optional checkbox.
const LIST = /^([ \t]*)([-*+]|\d+[.)])([ \t]+)(\[[ xX]\][ \t]+)?/u;
const URL = /^https?:\/\/\S+$/u;
// A last line that is a list marker and nothing more, perhaps with a checkbox: "-", "1.", "- [ ]".
const BARE_ITEM = /(?:^|\n)[ \t]*(?:[-*+]|\d+[.)])(?:[ \t]+\[[ xX]\])?$/u;
// NOTES-B23: the text as it is saved: without the blank lines and spaces around it, except the gap
// after a list marker that ends it. "- " is an item still to be written, and without the gap Enter
// and typing no longer treat it as one when the note is written again. The server settles it the
// same way.
export function settle(text: string): string {
    const end = text.trimEnd();
    const gap = /^[ \t]/u.test(text.slice(end.length)) && BARE_ITEM.test(end);
    return text.slice(0, end.length + (gap ? 1 : 0)).trimStart();
}
function lineAt(text: string, at: number) {
    const start = text.lastIndexOf('\n', at - 1) + 1;
    const stop = text.indexOf('\n', at);
    return { start, end: stop < 0 ? text.length : stop };
}
function marker(text: string, lineStart: number, lineEnd: number) {
    const match = LIST.exec(text.slice(lineStart, lineEnd));
    if (!match) return null;
    const [whole, indent = '', bullet = '', gap = '', box = ''] = match;
    return { whole, indent, bullet, gap, box };
}
// Enter inside a list item starts the next item with the same marker: numbers advance and a
// checkbox comes back unchecked. Enter on an item that is only its marker ends the list instead.
export function continueList(text: string, start: number, end: number): Edit | null {
    if (start !== end) return null;
    const line = lineAt(text, start);
    const item = marker(text, line.start, line.end);
    if (!item || start - line.start < item.whole.length) return null;
    if (!text.slice(line.start + item.whole.length, line.end).trim()) {
        const next = text.slice(0, line.start) + text.slice(line.end);
        return { text: next, start: line.start, end: line.start };
    }
    const number = /^\d+/u.exec(item.bullet);
    const bullet = number ? `${Number(number[0]) + 1}${item.bullet.slice(number[0].length)}` : item.bullet;
    const box = item.box ? `[ ]${item.box.slice(3)}` : '';
    const inserted = `\n${item.indent}${bullet}${item.gap}${box}`;
    const next = text.slice(0, start) + inserted + text.slice(start);
    return { text: next, start: start + inserted.length, end: start + inserted.length };
}
// Tab on a list line indents it by its marker's width, which nests it under the item above;
// Shift+Tab takes one such indent away. A selection spanning lines shifts every list line in it.
// Off a list line, Tab keeps moving focus.
export function shiftList(text: string, start: number, end: number, outdent: boolean): Edit | null {
    const first = lineAt(text, start);
    if (!marker(text, first.start, first.end)) return null;
    const last = lineAt(text, end);
    const lines = text.slice(first.start, last.end).split('\n');
    let firstDelta = 0;
    let total = 0;
    const shifted = lines.map((line, index) => {
        const item = marker(line, 0, line.length);
        if (!item) return line;
        const width = item.bullet.length + item.gap.length;
        const next = outdent ? line.replace(new RegExp(`^[ \\t]{0,${width}}`, 'u'), '') : ' '.repeat(width) + line;
        const delta = next.length - line.length;
        if (index === 0) firstDelta = delta;
        total += delta;
        return next;
    });
    const next = text.slice(0, first.start) + shifted.join('\n') + text.slice(last.end);
    // A selection anchored at the line start stays anchored there, so it still covers the line.
    return {
        text: next,
        start: start === first.start ? start : Math.max(first.start, start + firstDelta),
        end: Math.max(first.start, end + total),
    };
}
// Wraps the selection in a marker such as ** or *, or removes the marker when the selection is
// already wrapped in it. With nothing selected the caret lands between a fresh pair.
export function wrapSelection(text: string, start: number, end: number, mark: string): Edit {
    const width = mark.length;
    const inside = text.slice(start, end);
    const before = text.slice(start - width, start);
    const after = text.slice(end, end + width);
    if (start >= width && before === mark && after === mark)
        return {
            text: text.slice(0, start - width) + inside + text.slice(end + width),
            start: start - width,
            end: end - width,
        };
    if (inside.length >= width * 2 && inside.startsWith(mark) && inside.endsWith(mark))
        return {
            text: text.slice(0, start) + inside.slice(width, -width) + text.slice(end),
            start,
            end: end - width * 2,
        };
    return {
        text: text.slice(0, start) + mark + inside + mark + text.slice(end),
        start: start + width,
        end: end + width,
    };
}
// Turns the selection into a link: selected text becomes the label and the caret waits in the
// empty address; a selected address becomes the target and the caret waits in the empty label.
export function linkSelection(text: string, start: number, end: number): Edit {
    const inside = text.slice(start, end);
    if (URL.test(inside)) {
        const next = `${text.slice(0, start)}[](${inside})${text.slice(end)}`;
        return { text: next, start: start + 1, end: start + 1 };
    }
    const next = `${text.slice(0, start)}[${inside}]()${text.slice(end)}`;
    const caret = start + inside.length + 3;
    return { text: next, start: caret, end: caret };
}
// Pasting an address over a selection links the selection to it instead of replacing it.
export function pasteLink(text: string, start: number, end: number, pasted: string): Edit | null {
    const url = pasted.trim();
    if (start === end || !URL.test(url)) return null;
    const next = `${text.slice(0, start)}[${text.slice(start, end)}](${url})${text.slice(end)}`;
    const caret = end + url.length + 4;
    return { text: next, start: caret, end: caret };
}
// Toolbar (NOTES-B28): every line of the selection becomes a bullet or a checklist item, or, when
// every line already is one of that kind, the markers come off. Other markers are replaced.
// A line's leading room may carry a bidi mark, which Arabic keyboards insert before a marker.
const LINE = /^([ \t\u200e\u200f]*)(?:#{1,6}[ \t]+)?(?:(?:[-*+]|\d+[.)])[ \t]+)?(\[[ xX]\][ \t]+)?(.*)$/u;
// The lines the selection touches, rewritten one by one; the selection then covers the block. With
// nothing selected the caret goes to the end of its line, ready to write on.
function rewriteLines(text: string, start: number, end: number, rewrite: (lines: string[]) => string[]): Edit {
    const first = lineAt(text, start);
    const last = lineAt(text, end);
    const next = rewrite(text.slice(first.start, last.end).split('\n')).join('\n');
    const stop = first.start + next.length;

    return {
        text: text.slice(0, first.start) + next + text.slice(last.end),
        start: start === end ? stop : first.start,
        end: stop,
    };
}
export function toggleLines(text: string, start: number, end: number, kind: 'bullet' | 'checklist'): Edit {
    const prefix = kind === 'checklist' ? '- [ ] ' : '- ';
    return rewriteLines(text, start, end, (lines) => {
        const parsed = lines.map((line) => {
            const [, indent = '', box, rest = ''] = LINE.exec(line) ?? [];
            const bullet = /^[ \t\u200e\u200f]*(?:[-*+]|\d+[.)])[ \t]+/u.test(line);
            const marked = line.trim() ? (kind === 'checklist' ? Boolean(box) : bullet && !box) : null;
            return { indent, rest, marked };
        });
        const all = parsed.every((line) => line.marked !== false);
        // Nothing written on these lines yet: the marker is put down to write after.
        const blank = parsed.every((line) => line.marked === null);
        return parsed.map((line) =>
            !blank && (line.marked === null || all) ? line.indent + line.rest : line.indent + prefix + line.rest,
        );
    });
}
// Toolbar: a rule on a line of its own after the caret's line, the caret after it. A blank line is
// kept above it: right under text, `---` would turn that text into a heading.
export function insertDivider(text: string, _start: number, end: number): Edit {
    const line = lineAt(text, end);
    const blank = !text.slice(line.start, line.end).trim();
    const head = text.slice(0, blank ? line.start : line.end).replace(/\n+$/u, '');
    const before = `${head ? `${head}\n\n` : ''}---\n`;

    return { text: before + text.slice(line.end).replace(/^\n/u, ''), start: before.length, end: before.length };
}
// Toolbar (NOTES-B28): every line of the selection becomes a heading of the level, or, when every
// line already is one, the headings come off. Title is `##` and subtitle `###`, the levels refined
// content uses (B26), so a hand-written note and a refined one look the same. A heading and a
// list marker never share a line: applying one takes the other off.
export function toggleHeading(text: string, start: number, end: number, level: 2 | 3): Edit {
    const mark = '#'.repeat(level) + ' ';
    return rewriteLines(text, start, end, (lines) => {
        const all = lines.every((line) => line.replace(/^[ \t\u200e\u200f]*/u, '').startsWith(mark));
        return lines.map((line) => {
            const [, indent = '', , rest = ''] = LINE.exec(line) ?? [];
            return all ? indent + rest : indent + mark + rest;
        });
    });
}
// The edit a key asks for, if any. The modifier is Ctrl or Command; Alt is left alone because
// with Ctrl it types characters on some layouts.
export function editForKey(text: string, start: number, end: number, key: Key): Edit | null {
    if (key.mod) {
        const letter = (key.code?.startsWith('Key') ? key.code.slice(3) : key.key).toLowerCase();

        // Ctrl+T is the browser's own (a new tab) and never reaches the page.
        if (letter === 'l' && key.shift) return toggleLines(text, start, end, 'checklist');
        if (letter === 'b') return wrapSelection(text, start, end, '**');
        if (letter === 'i') return wrapSelection(text, start, end, '*');
        if (letter === 'k') return linkSelection(text, start, end);
        return null;
    }
    if (key.key === 'Enter' && !key.shift) return continueList(text, start, end);
    if (key.key === 'Tab') return shiftList(text, start, end, key.shift);
    return null;
}

// Writes an edit into the textarea before reporting it, so React finds the value it is about to
// set already there and leaves the selection where the edit put it.
export function applyEdit(element: HTMLTextAreaElement, edit: Edit | null, onChange: (draft: string) => void) {
    if (!edit) {
        return false;
    }

    element.value = edit.text;
    element.setSelectionRange(edit.start, edit.end);
    onChange(edit.text);

    return true;
}
