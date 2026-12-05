// NOTES-B25: where in the Markdown a click on its rendered form landed. Every rendered element says
// which part of the source it came from (`data-sourcepos`, lines and letters counted from 1), and the
// clicked run of text is looked for inside that part. `null` when the click was on nothing rendered.
export function caretAt(source: string, target: Element, selection: Selection | null): number | null {
    const block = target.closest('[data-sourcepos]');
    const place = /^(\d+):(\d+)-(\d+):(\d+)$/.exec(block?.getAttribute('data-sourcepos') ?? '');

    if (!block || !place) {
        return null;
    }

    const lines = source.split('\n');
    // The server counts letters; a string counts UTF-16 units, so an emoji is two here.
    const index = (line: number, letters: number) =>
        lines.slice(0, line - 1).reduce((sum, text) => sum + text.length + 1, 0) +
        Array.from(lines[line - 1] ?? '')
            .slice(0, letters)
            .join('').length;
    const start = index(Number(place[1]), Number(place[2]) - 1);
    const end = index(Number(place[3]), Number(place[4]));
    const text = selection?.anchorNode;

    if (text instanceof Text && block.contains(text)) {
        const found = source.slice(start, end).indexOf(text.data);

        if (found >= 0) {
            return start + found + selection!.anchorOffset;
        }
    }

    return end;
}
