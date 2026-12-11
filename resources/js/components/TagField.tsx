import { Plus, Tag as TagIcon, X } from 'lucide-react';
import { useEffect, useId, useRef, useState, type KeyboardEvent } from 'react';
import { createPortal } from 'react-dom';
import { useTranslations } from 'use-intl';

import { cn } from '@/lib/cn';

import { Input } from './Input';
import { recordField } from './RecordTitleField';

export const TAG_LIMIT = 5;

const TAG_LENGTH = 50;

type Props = {
    tags: string[];
    save: (tags: string[]) => void;
    /** The tags already in use where this record lives; the field offers the ones not on the record. */
    suggestions: string[];
    /** How many tags the record may carry: five, or a module's own limit (NOTES-I03). */
    limit?: number;
};

type Row = { tag: string; create?: boolean };

const same = (one: string, other: string) => one.toLowerCase() === other.toLowerCase();

// Ported from Enan's TagsEditor (PEOPLE-B10): chips with the remove button inside them, then one
// input. Typing filters the tags in use in a list under the input; a tag picked from the list is
// added at once, and a new name is added with Enter, a comma, or the list's own "Add" row. At
// five the input gives its place to a mark saying the record is full: there is nothing more to add.
export function TagField({ tags: saved, save: write, suggestions, limit = TAG_LIMIT }: Props) {
    const t = useTranslations('common');
    // What the reader has made of the tags so far. A second tag added before the first one's save has
    // come back must build on the first, not on the record as it was; it is re-based when the record changes.
    const [tags, setTags] = useState(saved);
    const [seen, setSeen] = useState(saved);
    // The newest list this field sent. Saves go one at a time, so the reply to an earlier one arrives
    // while a later one is still on its way; taking that reply would drop the tags added since.
    const [sent, setSent] = useState<string[] | null>(null);

    if (seen !== saved) {
        setSeen(saved);

        if (!sent || saved.join('\n') === sent.join('\n')) {
            setSent(null);
            setTags(saved);
        }
    }

    const chips = useRef<HTMLDivElement>(null);
    // The input goes away at the limit; when the keyboard was in it, it moves to the last tag instead of the page.
    const refocus = useRef(false);

    const save = (next: string[]) => {
        refocus.current = next.length >= limit && (chips.current?.contains(document.activeElement) ?? false);
        setTags(next);
        setSent(next);
        write(next);
    };

    useEffect(() => {
        if (refocus.current) {
            refocus.current = false;
            [...(chips.current?.querySelectorAll('button') ?? [])].at(-1)?.focus();
        }
    }, [tags]);
    const picker = useTagPicker(tags, save, suggestions, limit);

    return (
        <div ref={chips} className="flex min-w-0 flex-wrap items-center gap-1.5 py-1">
            {tags.map((tag) => (
                <span
                    key={tag}
                    className="inline-flex h-7 max-w-full items-center gap-1 rounded-full bg-text/8 ps-2.5 pe-1 text-xs"
                >
                    <bdi className="truncate leading-7">{tag}</bdi>
                    <button
                        type="button"
                        aria-label={t('removeTag', { tag })}
                        className="press flex size-5 shrink-0 items-center justify-center rounded-full text-text-muted outline-none hover:bg-text/10 hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50"
                        onClick={() => save(tags.filter((other) => other !== tag))}
                    >
                        <X className="size-3" aria-hidden={true} />
                    </button>
                </span>
            ))}
            {tags.length >= limit ? (
                <span
                    role="status"
                    className="inline-flex h-7 items-center rounded-full bg-accent/12 px-2.5 text-xs font-medium text-accent"
                >
                    {t('tagOverflow', { count: tags.length, limit })}
                </span>
            ) : (
                <div className="relative">
                    <Input
                        ref={picker.input}
                        autoComplete="off"
                        value={picker.draft}
                        aria-label={t('addTagLabel')}
                        placeholder={t('addTagPlaceholder')}
                        maxLength={TAG_LENGTH}
                        role="combobox"
                        aria-expanded={picker.open}
                        aria-controls={picker.open ? picker.listId : undefined}
                        aria-activedescendant={picker.open ? picker.activeId : undefined}
                        className={cn(recordField, 'h-8 w-32 px-2 text-sm')}
                        onChange={(event) => picker.type(event.target.value)}
                        onFocus={() => picker.setOpen(true)}
                        onKeyDown={picker.keyDown}
                        onBlur={(event) => picker.blur(event.target.value)}
                    />
                    {picker.open && (
                        <TagList picker={picker} label={t('tags')} addLabel={(tag) => t('addTagNamed', { tag })} />
                    )}
                </div>
            )}
        </div>
    );
}

type Picker = ReturnType<typeof useTagPicker>;

// The list is a dropdown like any other: it is drawn on the page, outside the record's glass, so it
// takes the dropdowns' own surface, and it sits under the input wherever the input is.
function TagList({ picker, label, addLabel }: { picker: Picker; label: string; addLabel: (tag: string) => string }) {
    const field = picker.input.current;

    if (!field) {
        return null;
    }

    const box = field.getBoundingClientRect();
    const rtl = getComputedStyle(field).direction === 'rtl';
    // Above the input where the window has no room below it, so no suggestion is ever off the screen.
    const above = box.bottom + 236 > window.innerHeight && box.top > 236;

    return createPortal(
        <ul
            id={picker.listId}
            role="listbox"
            data-slot="select-content"
            aria-label={label}
            className="fixed z-50 max-h-56 w-56 overflow-y-auto rounded-xl bg-popover p-1 text-sm text-popover-foreground shadow-lg ring-1 ring-foreground/10"
            style={{
                ...(above ? { bottom: window.innerHeight - box.top + 6 } : { top: box.bottom + 6 }),
                ...(rtl ? { right: window.innerWidth - box.right } : { left: box.left }),
            }}
        >
            {picker.rows.map((row, index) => (
                <li
                    key={row.tag}
                    id={`${picker.listId}-${index}`}
                    role="option"
                    aria-selected={index === picker.active}
                    className={cn(
                        'flex cursor-default items-center gap-2 rounded-lg px-2.5 py-2 select-none',
                        index === picker.active && 'bg-muted text-foreground',
                    )}
                    // On press, before the input loses focus and adds what was typed instead.
                    onMouseDown={(event) => {
                        event.preventDefault();
                        picker.add(row.tag);
                    }}
                    onMouseEnter={() => picker.setActive(index)}
                >
                    {row.create ? (
                        <span className="flex min-w-0 items-center gap-2 text-accent">
                            <Plus className="size-4 shrink-0" aria-hidden={true} />
                            <span className="truncate">{addLabel(row.tag)}</span>
                        </span>
                    ) : (
                        <>
                            <TagIcon className="size-4 shrink-0 text-text-muted" aria-hidden={true} />
                            <bdi className="min-w-0 flex-1 truncate">{row.tag}</bdi>
                        </>
                    )}
                </li>
            ))}
        </ul>,
        document.body,
    );
}

function useTagPicker(tags: string[], save: (tags: string[]) => void, suggestions: string[], limit: number) {
    const listId = useId();
    const input = useRef<HTMLInputElement>(null);
    const [draft, setDraft] = useState('');
    const [open, setOpen] = useState(false);
    const [active, setActive] = useState(0);
    const rows = rowsFor(suggestions, tags, draft);

    // The list is placed once, under the input; when the record scrolls it closes and does not drift.
    useEffect(() => {
        if (!open) {
            return;
        }

        // The list scrolling, or the input scrolling its own long text, is not the record moving.
        const close = (event: Event) => {
            const from = event.target as Element | null;

            if (from !== input.current && from?.id !== listId) {
                setOpen(false);
            }
        };

        window.addEventListener('scroll', close, true);

        return () => window.removeEventListener('scroll', close, true);
    }, [open, listId]);

    const add = (raw: string) => {
        const tag = raw.trim().slice(0, TAG_LENGTH);

        if (!tag) {
            return;
        }
        if (tags.length >= limit) {
            return;
        }

        setDraft('');
        setActive(0);
        // The input moves when a tag lands, and goes away at the limit: the list closes with the add and
        // opens again, where the input then is, with the next letter or arrow.
        setOpen(false);

        if (!tags.some((other) => same(other, tag))) {
            save([...tags, tag]);
        }
    };

    const keyDown = (event: KeyboardEvent<HTMLInputElement>) => {
        if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
            event.preventDefault();
            setOpen(true);

            if (rows.length) {
                setActive((index) => (index + (event.key === 'ArrowDown' ? 1 : -1) + rows.length) % rows.length);
            }
        } else if (event.key === 'Enter' || event.key === ',') {
            event.preventDefault();
            add(open && rows[active] ? rows[active].tag : event.currentTarget.value);
        } else if (event.key === 'Escape' && open) {
            // The list closes; the record behind it stays open.
            event.stopPropagation();
            setOpen(false);
        }
    };

    return {
        listId,
        input,
        setActive,
        draft,
        rows,
        active,
        activeId: rows[active] ? `${listId}-${active}` : undefined,
        open: open && rows.length > 0,
        setOpen,
        add,
        keyDown,
        type: (value: string) => {
            setDraft(value);
            setActive(0);
            setOpen(true);
        },
        blur: (value: string) => {
            setOpen(false);
            add(value);
        },
    };
}

/** The tags in use that are not on the record and match what is typed, then an "Add" row for a new name. */
function rowsFor(suggestions: string[], tags: string[], draft: string): Row[] {
    const typed = draft.trim();
    const rows: Row[] = suggestions
        .filter((tag) => !tags.some((other) => same(other, tag)))
        .filter((tag) => tag.toLowerCase().includes(typed.toLowerCase()))
        .slice(0, 8)
        .map((tag) => ({ tag }));

    if (typed && !rows.some((row) => same(row.tag, typed)) && !tags.some((tag) => same(tag, typed))) {
        rows.push({ tag: typed, create: true });
    }

    return rows;
}
