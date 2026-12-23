export type DiffPart = {
    kind: 'same' | 'added' | 'removed';
    text: string;
};

// Tokenize into words and whitespace/newlines so RTL/LTR runs stay intact at word boundaries.
function tokenize(text: string): string[] {
    return text.match(/\r?\n|[ \t]+|[^\s]+/gu) ?? [];
}

function merge(parts: DiffPart[]): DiffPart[] {
    const out: DiffPart[] = [];
    for (const part of parts) {
        if (!part.text) continue;
        const prev = out.at(-1);
        if (prev && prev.kind === part.kind) {
            prev.text += part.text;
        } else {
            out.push({ ...part });
        }
    }
    return out;
}

function lcsDiff(a: string[], b: string[]): DiffPart[] {
    const n = a.length;
    const m = b.length;
    const dp = new Uint32Array((n + 1) * (m + 1));
    const width = m + 1;

    for (let i = n - 1; i >= 0; i--) {
        for (let j = m - 1; j >= 0; j--) {
            dp[i * width + j] =
                a[i] === b[j]
                    ? dp[(i + 1) * width + (j + 1)] + 1
                    : Math.max(dp[(i + 1) * width + j], dp[i * width + (j + 1)]);
        }
    }

    const parts: DiffPart[] = [];
    let i = 0;
    let j = 0;
    while (i < n && j < m) {
        if (a[i] === b[j]) {
            parts.push({ kind: 'same', text: a[i] });
            i++;
            j++;
        } else if (dp[(i + 1) * width + j] >= dp[i * width + (j + 1)]) {
            parts.push({ kind: 'removed', text: a[i] });
            i++;
        } else {
            parts.push({ kind: 'added', text: b[j] });
            j++;
        }
    }
    while (i < n) parts.push({ kind: 'removed', text: a[i++] });
    while (j < m) parts.push({ kind: 'added', text: b[j++] });

    return merge(parts);
}

/**
 * Computes an RTL-safe word diff for typical notes, falling back to a line diff for very large
 * documents so diffing stays fast even up to the 50,000-character note cap.
 */
export function diffText(original: string, proposed: string): DiffPart[] {
    if (original === proposed) {
        return original ? [{ kind: 'same', text: original }] : [];
    }

    const a = tokenize(original);
    const b = tokenize(proposed);

    if (a.length * b.length <= 250_000) {
        return lcsDiff(a, b);
    }

    const aLines = original.split(/(?<=\n)/u);
    const bLines = proposed.split(/(?<=\n)/u);
    if (aLines.length * bLines.length <= 250_000) {
        return lcsDiff(aLines, bLines);
    }

    return merge([
        ...(original ? [{ kind: 'removed' as const, text: original }] : []),
        ...(proposed ? [{ kind: 'added' as const, text: proposed }] : []),
    ]);
}
