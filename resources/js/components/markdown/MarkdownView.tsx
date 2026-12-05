import { useEffect, useRef } from 'react';

import { cn } from '@/lib/cn';

import { caretAt } from './caret';

type Props = {
    /** The Markdown the HTML was made from. */
    source: string;
    /** Made and made safe by the server (`support::markdown::render`), and by nothing else. */
    html: string;
    className?: string | undefined;
    /** A click on the text asks to write there: the place in the source, when it can be told. */
    onEdit?: ((at: number | null) => void) | undefined;
    /** NOTES-B25: a click on a checklist box, counted from the top. Without it the boxes are inert. */
    onToggle?: ((index: number) => void) | undefined;
};

const BOXES = 'input[type=checkbox]';

// NOTES-B07: a note's content as it reads. Links open, boxes tick, and a click anywhere else asks
// to write at the clicked text.
export function MarkdownView({ source, html, className, onEdit, onToggle }: Props) {
    const root = useRef<HTMLDivElement>(null);

    useEffect(() => {
        // A block with no letters yet (an empty bullet, a lone "@") has no direction of its own to
        // follow, and "auto" would call it left-to-right: it takes the page's instead.
        for (const block of root.current?.querySelectorAll('[dir=auto]') ?? []) {
            if (!/\p{L}/u.test(block.textContent ?? '')) {
                block.removeAttribute('dir');
            }
        }

        for (const box of root.current?.querySelectorAll<HTMLInputElement>(BOXES) ?? []) {
            box.disabled = !onToggle;
            // A box is named after its item, so a screen reader says what is being ticked.
            box.setAttribute('aria-label', box.parentElement?.textContent?.trim() ?? '');
        }
    }, [html, onToggle]);

    return (
        // The keyboard's way in is the button the field puts beside this (NOTES-B25).
        // oxlint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-static-element-interactions
        <div
            ref={root}
            className={cn('markdown', className)}
            onClick={(event) => {
                const target = event.target as Element;

                if (target.closest('a')) {
                    return;
                }

                if (target.matches(BOXES)) {
                    // The box changes when the saved note comes back, never ahead of it.
                    event.preventDefault();
                    onToggle?.([...event.currentTarget.querySelectorAll(BOXES)].indexOf(target));

                    return;
                }

                const selection = window.getSelection();

                // Selecting text to copy it is not asking to write.
                if (selection?.isCollapsed !== false) {
                    onEdit?.(caretAt(source, target, selection));
                }
            }}
            // oxlint-disable-next-line react/no-danger
            dangerouslySetInnerHTML={{ __html: html }}
        />
    );
}
