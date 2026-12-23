import { useEffect, useEffectEvent, useRef, useState, type ReactNode, type RefObject } from 'react';
import { useTranslations } from 'use-intl';

import { cn } from '@/lib/cn';

import { recordField } from '../RecordTitleField';
import { Textarea } from '../Textarea';
import { EditorToolbar } from './EditorToolbar';
import { applyEdit, editForKey, pasteLink, settle } from './keys';
import { MarkdownView } from './MarkdownView';
import { roomed, unroomed } from './mentions';
import { useMentions, type Mentions } from './useMentions';

/** NOTES-B24: how long a changed draft waits before it is saved while the writing goes on. */
export const COMMIT_AFTER = 5000;

type Props = {
    /** The saved Markdown. */
    value: string;
    /** The saved Markdown as safe HTML, from the server. */
    html: string;
    /** The accessible name, such as "Content". */
    label: string;
    placeholder: string;
    save: (value: string | null) => void;
    /** NOTES-B25: ticks the checklist box at this place, counted from the top. */
    toggle: (index: number) => void;
    /** A record in the trash is read, not written. */
    readOnly?: boolean;
    /** NOTES-B28: the expanded view keeps the formatting in a row above the text. */
    toolbar?: boolean;
    /** What that row offers at its far end besides formatting. */
    toolbarEnd?: ReactNode;
    /** NOTES-B08: the people a typed `@` offers, and how a name that is not among them is added. */
    mentions?: Mentions | undefined;
    /** AI-B05: lets the host flush an unsaved draft immediately before starting AI generation. */
    flushRef?: RefObject<(() => string) | null>;
    /** AI-B05: reports when local typing differs from the last saved note value. */
    onDirtyChange?: (dirty: boolean) => void;
};

// Ported from Enan's MarkdownField. The content reads as formatted text; a click on it, or the
// button beside it, turns it into the Markdown it was written as, with the caret at the clicked
// text. Leaving saves. Between a save and its answer the field shows the words as they were typed,
// because the formatted text is made by the server.
export function MarkdownField({
    value,
    html,
    label,
    placeholder,
    save,
    toggle,
    readOnly = false,
    toolbar = false,
    toolbarEnd,
    mentions,
    flushRef,
    onDirtyChange,
}: Props) {
    const t = useTranslations('common');
    const names = mentions?.people.map((person) => person.full_name) ?? [];
    // The text as the field holds it: the note's, with room after each mention for its × (`ROOM`).
    const [draft, setDraft] = useState(() => roomed(value, names));
    const written = settle(unroomed(draft));
    const [seen, setSeen] = useState(value);
    const [editing, setEditing] = useState(false);
    // What this field has sent. A saved value that comes back equal to one of them leaves the draft,
    // which may have moved on, alone; any other change is someone else's, and re-bases it (NOTES-B24).
    const [sent, setSent] = useState([value]);
    const root = useRef<HTMLDivElement>(null);
    const box = useRef<HTMLTextAreaElement>(null);
    const caret = useRef<number | null>(null);
    if (seen !== value) {
        setSeen(value);

        if (!sent.includes(value)) {
            setDraft(roomed(value, names));
            setSent([value]);
        }
    }

    const commit = useEffectEvent(() => {
        const next = written;

        // Never the same text twice.
        if (next !== sent.at(-1)) {
            setSent([...sent, next]);
            save(next || null);
        }
    });
    const dirty = written !== value;

    useEffect(() => {
        if (!flushRef) return;
        flushRef.current = () => {
            commit();
            return written;
        };
        return () => {
            flushRef.current = null;
        };
    }, [flushRef, written]);

    useEffect(() => {
        onDirtyChange?.(dirty);
    }, [dirty, onDirtyChange]);
    const moved = editing && written !== sent.at(-1);

    // The clock starts when the draft first differs, and typing does not restart it.
    useEffect(() => {
        if (!moved) {
            return;
        }

        const timer = window.setTimeout(commit, COMMIT_AFTER);

        return () => window.clearTimeout(timer);
    }, [moved]);

    // Going back, or opening another page, takes the field away without the text being left first.
    useEffect(() => () => commit(), []);

    useEffect(() => {
        if (editing && box.current && document.activeElement !== box.current) {
            const at = caret.current ?? box.current.value.length;

            box.current.focus();
            box.current.setSelectionRange(at, at);
        }
    }, [editing]);

    const write = (place: number | null) => {
        // A place in the note is further along in the field by the rooms before it.
        caret.current = place === null ? null : roomed(value.slice(0, place), names).length;
        setEditing(true);
    };

    const bar = toolbar && !readOnly && (
        <EditorToolbar
            box={box}
            onChange={setDraft}
            writing={editing}
            // Leaving is what saves, so reading again is leaving the text.
            onWritingChange={(next) => (next ? write(null) : root.current?.focus())}
            end={toolbarEnd}
        />
    );

    // Under the formatting row the text sets its own margin, so the row spans the window.
    const pad = toolbar ? 'p-4' : 'px-2';
    const mention = useMentions({ mentions, names, draft, setDraft, editing, box, pad });

    // Nothing written yet: there is nothing to read, so the field is the place to write.
    if (editing || (!draft && !readOnly)) {
        return (
            <div ref={root} tabIndex={-1} className="flex min-w-0 grow flex-col outline-none">
                {bar}
                <div className="relative flex min-w-0 grow flex-col">
                    {mention.layer}
                    <Textarea
                        ref={box}
                        rows={3}
                        maxLength={50000}
                        aria-label={label}
                        placeholder={placeholder}
                        value={draft}
                        className={cn(
                            recordField,
                            // The window around the field is its frame, so the text takes no box of its own.
                            pad,
                            // Over its copy, which is what shows the words.
                            // Selected too, or the selection would paint the field's own letters, `@` included.
                            // Spaces a little wider, here and in the copy: a pill cannot push its neighbours away,
                            // so the room between it and the next word is the space itself.
                            // A selection that names a colour must name its ground too, or it has none and nothing
                            // shows as selected.
                            mentions &&
                                'text-transparent caret-text [word-spacing:0.22em] selection:bg-accent/35 selection:text-transparent',
                            'relative min-h-24 grow resize-none text-[length:inherit] leading-[inherit] hover:bg-transparent focus-visible:border-transparent focus-visible:bg-transparent focus-visible:ring-0 md:text-[length:inherit] dark:hover:bg-transparent dark:focus-visible:bg-transparent',
                        )}
                        {...mention.field}
                        onChange={(event) => {
                            setDraft(event.target.value);
                            mention.changed(event.target);
                        }}
                        onSelect={(event) => mention.selected(event.currentTarget)}
                        onFocus={() => setEditing(true)}
                        onBlur={() => {
                            commit();
                            setEditing(false);
                        }}
                        onKeyDown={(event) => {
                            const field = event.currentTarget;

                            // NOTES-B08: the list's keys, and a mention's, come before the text's.
                            if (mention.keyDown(event)) {
                                return;
                            }

                            // NOTES-B28: Esc leaves the text first; whatever holds the field hears the next one.
                            if (event.key === 'Escape' || (event.key === 'Enter' && (event.ctrlKey || event.metaKey))) {
                                event.preventDefault();
                                event.stopPropagation();
                                // The keyboard stays where the text is, so the next Esc is heard by what holds it.
                                root.current?.focus();

                                return;
                            }

                            const edit = event.altKey
                                ? null
                                : editForKey(field.value, field.selectionStart, field.selectionEnd, {
                                      key: event.key,
                                      code: event.code,
                                      mod: event.ctrlKey || event.metaKey,
                                      shift: event.shiftKey,
                                  });

                            if (applyEdit(field, edit, setDraft)) {
                                event.preventDefault();
                            }
                        }}
                        onPaste={(event) => {
                            const field = event.currentTarget;
                            const edit = pasteLink(
                                field.value,
                                field.selectionStart,
                                field.selectionEnd,
                                event.clipboardData.getData('text/plain'),
                            );

                            if (applyEdit(field, edit, setDraft)) {
                                event.preventDefault();
                            }
                        }}
                    />
                    {mention.list}
                </div>
            </div>
        );
    }

    const saved = written === value;

    return (
        <div ref={root} tabIndex={-1} className="relative flex min-w-0 grow flex-col outline-none">
            {bar}
            {/* Beside the text and not around it, so the boxes are not controls inside a control. */}
            {!readOnly && (
                <button
                    type="button"
                    className="sr-only rounded-md px-2 py-1 text-xs text-text-muted outline-none focus-visible:not-sr-only focus-visible:absolute focus-visible:end-0 focus-visible:top-0 focus-visible:z-10 focus-visible:bg-popover focus-visible:ring-3 focus-visible:ring-ring/50"
                    onClick={() => write(null)}
                >
                    {t('clickToWrite')}
                </button>
            )}
            {saved ? (
                <MarkdownView
                    source={value}
                    html={html}
                    className={cn('grow', pad, !readOnly && 'cursor-text')}
                    onEdit={readOnly ? undefined : write}
                    onToggle={readOnly ? undefined : toggle}
                />
            ) : (
                // Until the save answers, the words as typed: the server is what formats them.
                // oxlint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-static-element-interactions
                <div
                    dir="auto"
                    className={cn('plaintext grow cursor-text whitespace-pre-wrap', pad)}
                    onClick={() => write(null)}
                >
                    {unroomed(draft)}
                </div>
            )}
        </div>
    );
}
