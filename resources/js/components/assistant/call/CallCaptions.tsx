import { ArrowDown } from 'lucide-react';
import { memo, useCallback, useEffect, useRef, useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { cn } from '@/lib/cn';

import { detectTextDirection } from '../direction';
import type { CallLine } from '../types';

/** About how fast the voice speaks. The words arrive well before they are said, and come without their times. */
const SPOKEN_CHARS_A_SECOND = 14;
const FOLLOW_EVERY_MS = 300;
/** Closer to the end than this counts as being at it. */
const END_WITHIN_PX = 24;

type Props = {
    dir: 'rtl' | 'ltr';
    name: string;
    lines: CallLine[];
    /** The voice is saying the last line, or is about to. */
    answering: boolean;
    speaking: boolean;
    /** What comes under the words: the records looked up, and the change to decide on. */
    children?: ReactNode;
    /** Something under the words has to be decided, so it is kept in view. */
    deciding: boolean;
};

/** ASST-C03: what is said, following the voice down until the reader scrolls back. */
export function CallCaptions({ dir, name, lines, answering, speaking, deciding, children }: Props) {
    const t = useTranslations('assistant');
    const listRef = useRef<HTMLDivElement | null>(null);
    const contentRef = useRef<HTMLDivElement | null>(null);
    const since = useRef<number | null>(null);
    const last = useRef(0);
    /** Where it is on its way to. Sent there again, a smooth scroll starts over and never arrives. */
    const goal = useRef(0);
    const [following, setFollowing] = useState(true);

    const place = useCallback(() => {
        const list = listRef.current;
        if (!list || !following) return;
        let to = list.scrollHeight - list.clientHeight;
        const line = list.querySelector<HTMLElement>('[data-newest="assistant"]');
        if (line && answering && !deciding) {
            // The words being said stay around the middle, however long the answer is.
            const seconds = since.current === null ? 0 : (Date.now() - since.current) / 1_000;
            const said = Math.min(1, (seconds * SPOKEN_CHARS_A_SECOND) / Math.max(1, line.textContent.length));
            const top = line.getBoundingClientRect().top - list.getBoundingClientRect().top + list.scrollTop;
            to = Math.min(to, top + line.offsetHeight * said - list.clientHeight / 2);
        }
        // Never back up: that would move what is being read.
        if (to <= list.scrollTop + 1 || Math.abs(to - goal.current) < 1) return;
        goal.current = to;
        list.scrollTop = to;
    }, [following, answering, deciding]);

    useEffect(() => {
        since.current = speaking ? Date.now() : null;
    }, [speaking]);

    useEffect(() => {
        place();
        const pace = speaking ? setInterval(place, FOLLOW_EVERY_MS) : undefined;
        // The area also changes with the window, and with what stands under the words.
        const resized = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(place);
        if (listRef.current) resized?.observe(listRef.current);
        if (contentRef.current) resized?.observe(contentRef.current);
        return () => {
            clearInterval(pace);
            resized?.disconnect();
        };
    }, [place, speaking, lines]);

    const stopFollowing = () => {
        goal.current = 0;
        setFollowing(false);
    };

    const onScroll = () => {
        const list = listRef.current;
        if (!list) return;
        const below = list.scrollHeight - list.clientHeight - list.scrollTop;
        // Only the reader moves it up, or words that became fewer, which leave it at the very end.
        if (list.scrollTop < last.current && below > 1) stopFollowing();
        else if (below <= END_WITHIN_PX) setFollowing(true);
        last.current = list.scrollTop;
    };

    return (
        <div className="relative flex min-h-0 w-full flex-1 flex-col">
            <div
                ref={listRef}
                role="region"
                aria-label={t('callCaptions')}
                // Scrolled with the keyboard too.
                tabIndex={0}
                onScroll={onScroll}
                // Heard before it moves, so that arriving words do not pull it back.
                onWheel={({ deltaY }) => {
                    if (deltaY < 0 && (listRef.current?.scrollTop ?? 0) > 0) stopFollowing();
                }}
                className="call-captions min-h-0 flex-1 scroll-smooth overflow-y-auto overscroll-contain px-5 outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-accent motion-reduce:scroll-auto"
            >
                <div ref={contentRef} className="mx-auto flex min-h-full max-w-xl flex-col gap-3 py-5">
                    <Lines dir={dir} name={name} you={t('callYou')} lines={lines} />
                    {children}
                </div>
            </div>
            {!following && (
                <button
                    type="button"
                    onClick={() => {
                        setFollowing(true);
                        const list = listRef.current;
                        if (list) list.scrollTop = list.scrollHeight;
                    }}
                    className="press-wash absolute inset-x-0 bottom-2 mx-auto flex min-h-11 w-fit cursor-pointer items-center gap-1.5 rounded-full border border-border bg-surface px-4 text-sm font-medium shadow-lg outline-none focus-visible:ring-2 focus-visible:ring-accent"
                >
                    <ArrowDown className="size-4" aria-hidden={true} />
                    {t('callLatest')}
                </button>
            )}
        </div>
    );
}

/** Apart, since the rest of the screen is drawn again with every change in loudness. */
const Lines = memo(function Lines({
    dir,
    name,
    you,
    lines,
}: {
    dir: 'rtl' | 'ltr';
    name: string;
    you: string;
    lines: CallLine[];
}) {
    return lines.map((line, index) => {
        const newest = index === lines.length - 1;
        const user = line.who === 'user';
        return (
            <p
                key={index}
                data-newest={newest ? line.who : undefined}
                dir={detectTextDirection(line.text, dir)}
                className={cn(
                    '[overflow-wrap:anywhere]',
                    user
                        ? 'max-w-[85%] self-end rounded-2xl bg-text/[0.07] px-3.5 py-2 text-base leading-7'
                        : 'text-lg leading-8',
                    newest || user ? 'text-text' : 'text-text-muted',
                )}
            >
                <span className="sr-only">{user ? you : name}: </span>
                {line.text}
            </p>
        );
    });
});
