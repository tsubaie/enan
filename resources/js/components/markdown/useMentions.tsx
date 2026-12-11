import { Fragment, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type RefObject } from 'react';
import { useTranslations } from 'use-intl';

import { cn } from '@/lib/cn';

import { applyEdit } from './keys';
import { MentionMenu } from './MentionMenu';
import { ROOM, insertMention, mentionAt, mentionSpans, mentionable, type Mentionable } from './mentions';

/** Without `add`, a name that is nobody's is not offered: the field mentions only who is there. */
export type Mentions = { people: Mentionable[]; add?: (name: string) => Promise<unknown> };

type Options = {
    mentions: Mentions | undefined;
    /** The names of those people, which the field also reads. */
    names: string[];
    /** The text as the field holds it, rooms included. */
    draft: string;
    setDraft: (draft: string) => void;
    editing: boolean;
    box: RefObject<HTMLTextAreaElement | null>;
    /** The field's own padding, which the copy behind it must share to line up. */
    pad: string;
};

// NOTES-B08: everything a text field needs to mention people. A typed `@` opens a list under it; a
// mention is drawn as a pill, in a copy of the text behind the field (a textarea cannot draw one);
// and a mention is one piece, taken whole by a caret, a Backspace or its ×.
export function useMentions({ mentions, names, draft, setDraft, editing, box, pad }: Options) {
    const t = useTranslations('common');
    const menu = useId();
    const mirror = useRef<HTMLDivElement>(null);
    const list = useRef<HTMLUListElement>(null);
    // Where the caret is while writing, which is what says whether a mention is being typed.
    const [at, setAt] = useState(0);
    // The `@` whose list was closed, by a pick or by Esc: it stays closed until another is typed.
    const [closed, setClosed] = useState<number | null>(null);
    // Which line the arrows are on; `null` until they are used, so nothing is added by a stray Enter.
    const [line, setLine] = useState<number | null>(null);
    // A pill is its name and, when it has it, the room after it.
    const pills = mentionSpans(draft, names).map((span) => ({
        ...span,
        stop: span.end + (draft[span.end] === ROOM ? 1 : 0),
    }));
    const typing = editing && mentions ? mentionAt(draft, at) : null;
    // A mention already written is finished: the text after it on the line is not a name being typed.
    const mention = typing && pills.some((pill) => pill.start === typing.at && at > pill.end) ? null : typing;
    const offered = mention && mention.at !== closed ? mentionable(mentions?.people ?? [], mention.query) : [];
    const typed = mention?.query.trim() ?? '';
    const addable =
        mention &&
        mentions?.add &&
        mention.at !== closed &&
        typed &&
        !offered.some((person) => person.full_name === typed)
            ? typed
            : null;
    const lines = offered.length + (addable ? 1 : 0);
    // Unmoved, the keyboard is on the first person, and on no line at all when only "Add" is offered.
    const active = Math.min(line ?? (offered.length > 0 ? 0 : -1), lines - 1);
    const opened = lines > 0 ? mention?.at : undefined;

    // The list opens under the `@` it answers. The copy of the text is what can say where that is: a
    // textarea does not tell where its letters are.
    useLayoutEffect(() => {
        const copy = mirror.current;
        const popup = list.current;

        if (opened === undefined || !copy || !popup) {
            return;
        }

        const walker = document.createTreeWalker(copy, NodeFilter.SHOW_TEXT);
        let left = opened;
        let text = walker.nextNode() as Text | null;

        for (; text && left >= text.data.length; text = walker.nextNode() as Text | null) {
            left -= text.data.length;
        }

        const range = document.createRange();

        if (!text || !('getBoundingClientRect' in range)) {
            return;
        }

        range.setStart(text, left);
        range.setEnd(text, left + 1);

        const sign = range.getBoundingClientRect();
        const frame = copy.getBoundingClientRect();
        const rtl = getComputedStyle(copy).direction === 'rtl';
        const room = Math.max(frame.width - popup.offsetWidth, 0);
        const side = Math.min(Math.max(rtl ? frame.right - sign.right : sign.left - frame.left, 0), room);

        popup.style.top = `${sign.bottom - frame.top + 4}px`;
        popup.style.left = rtl ? 'auto' : `${side}px`;
        popup.style.right = rtl ? `${side}px` : 'auto';
        popup.scrollIntoView({ block: 'nearest' });
    }, [opened, draft, lines]);

    // Takes the whole mention out of the text: its name and its room.
    const remove = (pill: { start: number; stop: number }, andSpace: boolean) => {
        const field = box.current;

        if (field) {
            const rest = field.value.slice(pill.stop);
            const text = field.value.slice(0, pill.start) + (andSpace ? rest.replace(/^ /u, '') : rest);

            applyEdit(field, { text, start: pill.start, end: pill.start }, setDraft);
            setAt(pill.start);
        }
    };

    async function pick(index: number) {
        const field = box.current;

        if (!field || !mention) {
            return;
        }

        const person = offered[index];
        const name = person?.full_name ?? addable;

        if (!name) {
            return;
        }

        setClosed(mention.at);

        // A new name is a person first: the save that follows finds them by it.
        if (!person) {
            try {
                await mentions?.add?.(name);
            } catch {
                return;
            }
        }

        applyEdit(field, insertMention(field.value, mention.at, field.selectionStart, name, `${ROOM} `), setDraft);
        setAt(field.selectionStart);
    }

    return {
        /** What the field says of the open list. */
        field: {
            'aria-controls': lines > 0 ? menu : undefined,
            'aria-activedescendant': lines > 0 && active >= 0 ? `${menu}-${active}` : undefined,
        },
        /** The text was typed in. */
        changed(field: HTMLTextAreaElement) {
            setAt(field.selectionStart);
            setLine(null);
        },
        /** The caret or the selection moved. A mention is one piece: landing inside one takes all of it. */
        selected(field: HTMLTextAreaElement) {
            const inside = (place: number) => pills.find((pill) => pill.start < place && place < pill.stop);
            const first = inside(field.selectionStart);
            const last = inside(field.selectionEnd);

            if (first || last) {
                field.setSelectionRange(first?.start ?? field.selectionStart, last?.stop ?? field.selectionEnd);
            }

            setAt(field.selectionStart);
        },
        /** Whether the key was the list's or a mention's, and so is not the text's. */
        keyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
            const field = event.currentTarget;

            // While the list is open the keys that would move, break or leave the text are its own.
            if (lines > 0 && mention) {
                const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];

                if (step) {
                    event.preventDefault();
                    setLine(active < 0 && step < 0 ? lines - 1 : (active + step + lines) % lines);

                    return true;
                }
                if (event.key === 'Escape' || (active >= 0 && ['Enter', 'Tab'].includes(event.key))) {
                    event.preventDefault();
                    event.stopPropagation();

                    if (event.key === 'Escape') {
                        setClosed(mention.at);
                    } else {
                        void pick(active);
                    }

                    return true;
                }
            }

            const whole =
                event.key === 'Backspace' && field.selectionStart === field.selectionEnd
                    ? pills.find((pill) => pill.stop === field.selectionStart)
                    : undefined;

            // One Backspace after a mention takes all of it.
            if (whole) {
                event.preventDefault();
                remove(whole, false);
            }

            return whole !== undefined;
        },
        /** The words are read from this copy behind the field; the field keeps the caret and the selection. */
        layer: mentions && (
            <div
                ref={mirror}
                aria-hidden={true}
                dir={draft ? 'auto' : undefined}
                className={cn(
                    'plaintext pointer-events-none absolute inset-0 border border-transparent py-2 wrap-break-word whitespace-pre-wrap [word-spacing:0.22em]',
                    pad,
                )}
            >
                {pills.map((pill, index) => (
                    <Fragment key={pill.start}>
                        {draft.slice(pills[index - 1]?.stop ?? 0, pill.start)}
                        <mark className="mention-typed">
                            {/* The `@` stays in the text and is drawn as a small figure. */}
                            <span>@</span>
                            {draft.slice(pill.start + 1, pill.end)}
                            {pill.stop > pill.end && (
                                <span>
                                    {ROOM}
                                    <button
                                        type="button"
                                        className="press"
                                        tabIndex={-1}
                                        aria-label={t('mentionRemove', { name: draft.slice(pill.start + 1, pill.end) })}
                                        // Pressed without leaving the text: leaving would save and close it.
                                        onPointerDown={(event) => {
                                            event.preventDefault();
                                            remove(pill, true);
                                        }}
                                    />
                                </span>
                            )}
                        </mark>
                    </Fragment>
                ))}
                {/* A last empty line has no height of its own without something on it. */}
                {`${draft.slice(pills.at(-1)?.stop ?? 0)}​`}
            </div>
        ),
        list: lines > 0 && (
            <MentionMenu id={menu} ref={list} people={offered} addable={addable} active={active} pick={pick} />
        ),
    };
}
