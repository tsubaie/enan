import { AtSign, Pin, Trash2 } from 'lucide-react';
import { Fragment, useId, useRef, useState } from 'react';
import { useFormatter, useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { FoldMore } from '@/components/FoldMore';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/Popover';
import { RecordSection } from '@/components/RecordSection';
import { Textarea } from '@/components/Textarea';
import { mentionSpans, unroomed, type Mentionable } from '@/components/markdown/mentions';
import { useMentions } from '@/components/markdown/useMentions';
import { cn } from '@/lib/cn';

import type { Comment } from './types';

type Props = {
    /** Newest first. */
    comments: Comment[];
    /** Decided by the server's policy, which also refuses the post itself. */
    canComment: boolean;
    /** Posts the comment; the record is then asked for again. A rejection keeps what was written. */
    submit: (body: string) => Promise<void>;
    /** The signed-in member's name, kept for callers that pass it. */
    me?: string | undefined;
    /** Gives the reader's thumbs-up to a comment, or takes it back. Offered where a comment may be written. */
    like?: Mark;
    /** Pins a comment above the rest, or lets it go. Offered where a comment may be written. */
    pin?: Mark;
    /** How many pins the record holds. One more takes the oldest one's place, after the reader agrees. */
    maxPinned?: number;
    /** EP-B55: deletes a comment for good. Offered on the comments the server says the reader may delete. */
    remove?: (comment: Comment) => Promise<void>;
    /** EP-B54: the people a typed `@` offers, and whose names read as pills in a comment. */
    people?: Mentionable[] | undefined;
};

type Mark = (comment: Comment, on: boolean) => Promise<void>;

// Quiet icon control on a comment (Pin, Delete), with an expanded hit area for comfortable
// pointer and touch targeting without adding visual height.
const iconAction =
    'press relative inline-flex size-5.5 items-center justify-center rounded-full outline-none transition-[opacity,color,background-color] after:absolute after:-inset-1.5 enabled:cursor-pointer enabled:hover:bg-text/8 enabled:hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50 pointer-coarse:after:-inset-2.5';
const waits =
    'opacity-0 group-focus-within/comment:opacity-100 group-hover/comment:opacity-100 pointer-coarse:opacity-100';

const SHOWN = 1;
// The server's own limit (`NewComment`), and where the count of what is left comes into view.
const LIMIT = 1000;
const NEAR = 800;

// EP-B53: the comments on a record, for every module. A single-line frosted composer leads the
// section; the comments follow newest first as a compact, borderless thread inset from the start
// edge, with an emoji thumbs-up reaction pill and quiet icon actions. More than two fold: the first
// shows, and the second dissolves into "Show more" (FoldMore).
export function EntityComments({ comments, canComment, submit, like, pin, remove, maxPinned = 1, people }: Props) {
    const t = useTranslations('common');
    const names = people?.map((person) => person.full_name) ?? [];
    const [open, setOpen] = useState(false);
    const pinned = comments.filter((comment) => comment.pinned).length;
    // Folded, the first comment shows: the pinned one when there is one, since pins lead the list.
    const folds = comments.length > SHOWN + 1;
    const shown = open || !folds ? comments : comments.slice(0, SHOWN);

    if (!canComment && comments.length === 0) {
        return null;
    }

    return (
        <RecordSection
            ruled={true}
            title={t('comments.title')}
            aside={
                comments.length > 0 && (
                    <span className="rounded-md bg-text/8 px-1.5 py-px text-[0.6875rem] font-medium tabular-nums">
                        {comments.length}
                    </span>
                )
            }
        >
            {canComment && <Composer submit={submit} people={people} />}
            {comments.length > 0 && (
                <ul className="comment-mentions grid min-w-0 gap-6 ps-7 pe-2 pt-4">
                    {shown.map((comment) => (
                        <li key={comment.id} className="group/comment">
                            <Line
                                names={names}
                                comment={comment}
                                like={canComment ? like : undefined}
                                pin={canComment ? pin : undefined}
                                remove={canComment ? remove : undefined}
                                replaces={pinned >= maxPinned ? maxPinned : 0}
                            />
                        </li>
                    ))}
                </ul>
            )}
            {folds && (
                <FoldMore
                    open={open}
                    toggle={() => setOpen(!open)}
                    peek={
                        <span className="comment-mentions ps-7 pe-2 pt-2.5">
                            <Line comment={comments[SHOWN]!} names={names} brief={true} />
                        </span>
                    }
                />
            )}
        </RecordSection>
    );
}

function Initial({ name }: { name: string }) {
    return (
        <span
            aria-hidden={true}
            className="flex size-7 shrink-0 items-center justify-center rounded-full bg-linear-to-b from-text/16 to-text/7 text-[0.6875rem] font-semibold text-text/90 ring-1 ring-text/10"
        >
            {String.fromCodePoint(name.trim().codePointAt(0) ?? 0x2022)}
        </span>
    );
}

type LineProps = {
    comment: Comment;
    like?: Mark | undefined;
    pin?: Mark | undefined;
    remove?: Props['remove'];
    /** The record's pins are all taken, this many: pinning this comment unpins the oldest, so it asks first. */
    replaces?: number;
    /** One line of the text, for the picture inside "Show more". */
    brief?: boolean;
    /** EP-B54: the names that read as mentions after an `@`. */
    names: string[];
};

// A compact, borderless comment sitting directly on the frosted panel: avatar on the start side,
// author name with muted timestamp and inline pin toggle, body text, and an emoji reaction pill.
function Line({ comment, like, pin, remove, replaces = 0, brief = false, names }: LineProps) {
    const t = useTranslations('common');
    const [busy, setBusy] = useState(false);
    const [asking, setAsking] = useState(false);
    const [deleting, setDeleting] = useState(false);

    // The page says what went wrong; the record is asked for again either way.
    const run = (write: Promise<void>) => {
        setBusy(true);
        void write.catch(() => {}).finally(() => setBusy(false));
    };
    const format = useFormatter();
    const when = new Date(comment.created_at);
    const name = comment.author?.name ?? t('comments.formerMember');
    const hasFooter = !brief && Boolean(like || comment.likes > 0 || (remove && comment.can_delete));

    return (
        <span className={cn('flex min-w-0 items-start gap-2.5', brief && 'pb-2')}>
            <span className="mt-0.5 flex shrink-0">
                <Initial name={name} />
            </span>
            <span className="grid min-w-0 flex-1 gap-0.5">
                <span className="flex flex-wrap items-center gap-x-1.5">
                    <bdi className="text-xs font-semibold text-text">{name}</bdi>
                    <span aria-hidden={true} className="text-[0.6875rem] text-text-muted/40">
                        ·
                    </span>
                    <time
                        dateTime={comment.created_at}
                        title={format.dateTime(when, { dateStyle: 'medium', timeStyle: 'short' })}
                        className="text-[0.6875rem] text-text-muted/65"
                    >
                        {format.relativeTime(when, new Date())}
                    </time>
                    {!brief && (pin || comment.pinned) && (
                        // A pin that would push another one out is not taken on one press:
                        // a small note beside the pin says so, and its button does it.
                        <Popover
                            open={asking}
                            onOpenChange={(next) => {
                                if (next && pin && (comment.pinned || replaces === 0)) {
                                    run(pin(comment, !comment.pinned));
                                } else {
                                    setAsking(next);
                                }
                            }}
                        >
                            <PopoverTrigger
                                render={
                                    <button
                                        type="button"
                                        aria-pressed={comment.pinned}
                                        aria-label={t('comments.pin')}
                                        title={comment.pinned ? t('comments.unpin') : t('comments.pin')}
                                        disabled={!pin || busy}
                                        className={cn(
                                            iconAction,
                                            comment.pinned ? 'text-accent' : 'text-text-muted/65',
                                            !comment.pinned && !asking && waits,
                                        )}
                                    />
                                }
                            >
                                <Pin
                                    aria-hidden={true}
                                    className="size-3"
                                    fill={comment.pinned ? 'currentColor' : 'none'}
                                />
                            </PopoverTrigger>
                            <PopoverContent side="bottom" align="start" className="grid w-64 gap-3 p-3.5">
                                <p className="text-[0.8125rem] leading-relaxed">
                                    {t('comments.pinReplaces', { count: replaces })}
                                </p>
                                <div className="flex justify-end gap-2">
                                    <Button variant="ghost" size="sm" onClick={() => setAsking(false)}>
                                        {t('cancel')}
                                    </Button>
                                    <Button
                                        size="sm"
                                        onClick={() => {
                                            setAsking(false);

                                            if (pin) {
                                                run(pin(comment, true));
                                            }
                                        }}
                                    >
                                        {t('comments.pinInstead')}
                                    </Button>
                                </div>
                            </PopoverContent>
                        </Popover>
                    )}
                </span>
                <span
                    dir="auto"
                    className={cn(
                        'text-[0.8125rem] leading-relaxed text-text/88',
                        brief ? 'truncate' : 'wrap-anywhere whitespace-pre-wrap',
                    )}
                >
                    <Body text={comment.body} names={names} />
                </span>
                {hasFooter && (
                    <span className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 pointer-coarse:gap-x-3">
                        {(like || comment.likes > 0) && (
                            <button
                                type="button"
                                aria-pressed={comment.liked}
                                aria-label={t('comments.like')}
                                title={t('comments.like')}
                                disabled={!like || busy}
                                className={cn(
                                    'press group/like relative inline-flex h-5.5 items-center gap-1 rounded-full text-[0.6875rem] font-medium outline-none transition-colors after:absolute after:-inset-1 enabled:cursor-pointer focus-visible:ring-3 focus-visible:ring-ring/50 pointer-coarse:after:-inset-2',
                                    comment.likes > 0
                                        ? comment.liked
                                            ? 'bg-accent/16 px-2 text-accent ring-1 ring-accent/25'
                                            : 'bg-text/[0.07] px-2 text-text/85 enabled:hover:bg-text/[0.11]'
                                        : 'bg-text/[0.05] px-1.5 text-text-muted/75 enabled:hover:bg-text/[0.09] enabled:hover:text-text',
                                )}
                                onClick={() => like && run(like(comment, !comment.liked))}
                            >
                                <span
                                    aria-hidden={true}
                                    className={cn(
                                        'text-xs leading-none transition-[opacity,filter]',
                                        comment.likes === 0 &&
                                            'opacity-70 grayscale-[0.35] group-hover/like:opacity-100 group-hover/like:grayscale-0',
                                    )}
                                >
                                    👍
                                </span>
                                {comment.likes > 0 && <span className="tabular-nums">{comment.likes}</span>}
                            </button>
                        )}
                        {remove && comment.can_delete && (
                            // EP-B55: a deleted comment does not come back, so the press asks first.
                            <Popover open={deleting} onOpenChange={setDeleting}>
                                <PopoverTrigger
                                    render={
                                        <button
                                            type="button"
                                            aria-label={t('comments.delete')}
                                            title={t('comments.delete')}
                                            disabled={busy}
                                            className={cn(
                                                iconAction,
                                                'text-text-muted/65 enabled:hover:text-danger',
                                                !deleting && waits,
                                            )}
                                        />
                                    }
                                >
                                    <Trash2 aria-hidden={true} className="size-3" />
                                </PopoverTrigger>
                                <PopoverContent side="bottom" align="start" className="grid w-64 gap-3 p-3.5">
                                    <p className="text-[0.8125rem] leading-relaxed">{t('comments.deleteConfirm')}</p>
                                    <div className="flex justify-end gap-2">
                                        <Button variant="ghost" size="sm" onClick={() => setDeleting(false)}>
                                            {t('cancel')}
                                        </Button>
                                        <Button
                                            variant="secondary"
                                            size="sm"
                                            className="text-danger"
                                            onClick={() => {
                                                setDeleting(false);
                                                run(remove(comment));
                                            }}
                                        >
                                            {t('comments.delete')}
                                        </Button>
                                    </div>
                                </PopoverContent>
                            </Popover>
                        )}
                    </span>
                )}
            </span>
        </span>
    );
}

// EP-B54: a mention is its text, `@Name`, and reads as the pill a note draws: a small figure, then the name.
function Body({ text, names }: { text: string; names: string[] }) {
    const spans = mentionSpans(text, names);

    return (
        <>
            {spans.map((span, index) => (
                <Fragment key={span.start}>
                    {text.slice(spans[index - 1]?.end ?? 0, span.start)}
                    <mark className="mention">
                        <i aria-hidden={true} />
                        <bdi>{text.slice(span.start + 1, span.end)}</bdi>
                    </mark>
                </Fragment>
            ))}
            {text.slice(spans.at(-1)?.end ?? 0)}
        </>
    );
}

function Composer({ submit, people }: Pick<Props, 'submit' | 'people'>) {
    const t = useTranslations('common');
    const box = useRef<HTMLTextAreaElement>(null);
    // The text as the box holds it: with the room after each mention (`ROOM`), which is not posted.
    const [draft, setDraft] = useState('');
    const [focused, setFocused] = useState(false);
    const [pending, setPending] = useState(false);
    const written = unroomed(draft);
    const body = written.trim();
    const counter = useId();
    const left = LIMIT - written.length;
    const near = written.length >= NEAR;
    const mention = useMentions({
        mentions: people && { people },
        names: people?.map((person) => person.full_name) ?? [],
        draft,
        setDraft,
        editing: focused,
        box,
        // The box's own padding and bidi, which the copy behind it shares to line up.
        pad: 'plaintext px-0 py-1',
    });

    async function post() {
        if (body === '' || pending) {
            return;
        }

        setPending(true);

        try {
            await submit(body);
            setDraft('');
        } catch {
            // The page says what went wrong; the words stay to be sent again.
        } finally {
            setPending(false);
        }
    }

    function insertMention() {
        const element = box.current;

        if (!element) {
            return;
        }

        const start = element.selectionStart ?? draft.length;
        const end = element.selectionEnd ?? draft.length;
        const needsSpace = start > 0 && !/\s/.test(draft[start - 1] ?? '');
        const insert = needsSpace ? ' @' : '@';
        const next = `${draft.slice(0, start)}${insert}${draft.slice(end)}`;
        const caret = start + insert.length;

        setDraft(next);
        setFocused(true);
        element.focus();
        requestAnimationFrame(() => {
            element.setSelectionRange(caret, caret);
            mention.changed(element);
        });
    }

    return (
        <form
            className="comment-mentions px-2"
            onSubmit={(event) => {
                event.preventDefault();
                void post();
            }}
        >
            <div className="flex min-w-0 items-end gap-1.5 rounded-2xl bg-text/[0.05] py-1.5 ps-3.5 pe-1.5 ring-1 ring-text/10 transition-colors focus-within:bg-text/[0.07] focus-within:ring-text/20">
                {/* The box and the copy of its text behind it, which is what draws a mention as a pill. */}
                <div className="relative min-w-0 flex-1 text-base leading-6 md:text-sm">
                    {mention.layer}
                    <Textarea
                        ref={box}
                        value={draft}
                        rows={1}
                        maxLength={LIMIT + draft.length - written.length}
                        aria-describedby={near ? counter : undefined}
                        enterKeyHint="send"
                        aria-label={t('comments.write')}
                        placeholder={t('comments.write')}
                        className={cn(
                            'plaintext relative min-h-0 resize-none border-transparent bg-transparent px-0 py-1 leading-6 focus-visible:border-transparent focus-visible:ring-0 dark:bg-transparent',
                            // Over its copy, which shows the words: see MarkdownField.
                            people &&
                                'text-transparent caret-text [word-spacing:0.22em] selection:bg-accent/35 selection:text-transparent',
                        )}
                        {...mention.field}
                        onChange={(event) => {
                            setDraft(event.target.value);
                            mention.changed(event.target);
                        }}
                        onSelect={(event) => mention.selected(event.currentTarget)}
                        onFocus={() => setFocused(true)}
                        onBlur={() => setFocused(false)}
                        onKeyDown={(event) => {
                            // EP-B54: the list's keys, and a mention's, come before posting.
                            if (mention.keyDown(event)) {
                                return;
                            }

                            // Enter posts, as in a conversation; Shift+Enter is a new line. Enter that
                            // only confirms a composed character (Arabic, CJK input) posts nothing.
                            if (event.key !== 'Enter' || event.shiftKey || event.altKey) {
                                return;
                            }

                            event.preventDefault();

                            if (!event.nativeEvent.isComposing && !event.repeat) {
                                void post();
                            }
                        }}
                    />
                    {mention.list}
                </div>
                {near && (
                    <span
                        id={counter}
                        className={cn(
                            'mb-1.5 shrink-0 px-1 text-[0.6875rem] font-medium tabular-nums',
                            left <= 20 ? 'text-danger' : 'text-text-muted',
                        )}
                    >
                        <span aria-hidden={true}>{left}</span>
                        <span className="sr-only">{t('comments.left', { count: left })}</span>
                    </span>
                )}
                {people && people.length > 0 && (
                    <button
                        type="button"
                        aria-label="@"
                        className="press mb-0.5 flex size-7 shrink-0 items-center justify-center rounded-full text-text-muted/75 transition-colors hover:bg-text/8 hover:text-text focus-visible:outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
                        onMouseDown={(event) => event.preventDefault()}
                        onClick={insertMention}
                    >
                        <AtSign aria-hidden={true} className="size-3.5" />
                    </button>
                )}
                <Button
                    type="submit"
                    size="sm"
                    disabled={body === '' || pending}
                    className="mb-0.5 h-7 shrink-0 rounded-full px-3.5 text-xs font-medium"
                >
                    {t('comments.post')}
                </Button>
            </div>
        </form>
    );
}
