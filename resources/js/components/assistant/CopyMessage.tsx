import { Check, Copy, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { cn } from '@/lib/cn';

import { asPlainText } from './citations';
import type { TurnView } from './types';

const ICONS = { messageCopied: Check, messageCopyFailed: X };

/** The answer as it is drawn, so a table is pasted as a table: record links become their names. */
function drawnAnswer(button: HTMLElement): string | null {
    const drawn = button.closest('[data-role="assistant"]')?.querySelector('.markdown');
    if (!drawn) return null;

    const copy = drawn.cloneNode(true) as HTMLElement;
    copy.querySelectorAll('button').forEach((link) => link.replaceWith(link.textContent));
    copy.querySelectorAll('table').forEach((table) => table.setAttribute('border', '1'));
    copy.dir = drawn.parentElement?.dir ?? '';

    return copy.outerHTML;
}

async function copyTurn(turn: TurnView, button: HTMLElement) {
    const text = asPlainText(turn.content, turn.citations);
    const html = drawnAnswer(button);
    if (!html || typeof ClipboardItem === 'undefined') return navigator.clipboard.writeText(text);

    return navigator.clipboard.write([
        new ClipboardItem({
            'text/plain': new Blob([text], { type: 'text/plain' }),
            'text/html': new Blob([html], { type: 'text/html' }),
        }),
    ]);
}

/**
 * ASST-B15: copies one question or answer. An answer's button is named, in the line that ends it. A question's is an
 * icon beside its bubble, there on pointing at the question, on focus, and always on a touch screen.
 */
export function CopyMessage({ turn }: { turn: TurnView }) {
    const t = useTranslations('assistant');
    const [outcome, setOutcome] = useState<'messageCopied' | 'messageCopyFailed' | null>(null);
    const isAnswer = turn.role === 'assistant';
    const name = t(isAnswer ? 'copyAnswer' : 'copyQuestion');
    const Icon = outcome ? ICONS[outcome] : Copy;

    useEffect(() => {
        if (!outcome) return;
        const timer = window.setTimeout(() => setOutcome(null), 2000);
        return () => window.clearTimeout(timer);
    }, [outcome]);

    if (!turn.content.trim()) return null;

    return (
        <>
            <Button
                type="button"
                variant="ghost"
                size={isAnswer ? 'sm' : 'icon-sm'}
                aria-label={name}
                title={outcome ? t(outcome) : name}
                className={cn(
                    'shrink-0 text-text-muted hover:text-text',
                    isAnswer
                        ? 'h-8 gap-1.5 px-2 text-xs font-normal pointer-coarse:h-11'
                        : 'opacity-0 transition-opacity group-hover/turn:opacity-100 focus-visible:opacity-100 pointer-coarse:size-11 pointer-coarse:opacity-100',
                    outcome && 'opacity-100',
                )}
                // Over plain HTTP a browser has no clipboard, which rejects here as a refusal does.
                onClick={(event) =>
                    void copyTurn(turn, event.currentTarget).then(
                        () => setOutcome('messageCopied'),
                        () => setOutcome('messageCopyFailed'),
                    )
                }
            >
                <Icon className="size-3.5" aria-hidden={true} />
                {isAnswer && (outcome ? t(outcome) : name)}
            </Button>
            <span role="status" className="sr-only">
                {outcome && t(outcome)}
            </span>
        </>
    );
}
