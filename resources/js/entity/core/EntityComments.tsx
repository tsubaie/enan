import { ArrowUp, Pin, ThumbsUp } from 'lucide-react';
import { useId, useState } from 'react';
import { useFormatter, useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { FoldMore } from '@/components/FoldMore';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/Popover';
import { RecordSection } from '@/components/RecordSection';
import { Textarea } from '@/components/Textarea';
import { cn } from '@/lib/cn';

import type { Comment } from './types';

type Props = {
    /** Newest first. */
    comments: Comment[];
    /** Decided by the server's policy, which also refuses the post itself. */
    canComment: boolean;
    /** Posts the comment; the record is then asked for again. A rejection keeps what was written. */
    submit: (body: string) => Promise<void>;
    /** The signed-in member's name, for the mark beside the box. */
    me?: string | undefined;
    /** Gives the reader's thumbs-up to a comment, or takes it back. Offered where a comment may be written. */
    like?: Mark;
    /** Pins a comment above the rest, or lets it go. Offered where a comment may be written. */
    pin?: Mark;
    /** How many pins the record holds. One more takes the oldest one's place, after the reader agrees. */
    maxPinned?: number;
};

type Mark = (comment: Comment, on: boolean) => Promise<void>;

// A mark on a comment (thumbs-up, pin): what is set stays in view, and what is only offered waits
// for the pointer or the keyboard, and stays where nothing hovers. On touch a mark keeps its size,
// so the comment's lines stay where they are, and takes a 44px target from an invisible box.
const mark =
    'relative flex h-6 min-w-6 items-center justify-center gap-1 rounded-full px-1.5 text-[0.6875rem] font-medium outline-none transition-[opacity,color,background-color] after:absolute after:-inset-1 enabled:hover:bg-text/8 enabled:hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50 pointer-coarse:after:-inset-2.5';
const waits =
    'opacity-0 group-focus-within/comment:opacity-100 group-hover/comment:opacity-100 pointer-coarse:opacity-100';

const SHOWN = 1;
// The server's own limit (`NewComment`), and where the count of what is left comes into view.
const LIMIT = 1000;
const NEAR = 800;
// The comments start where the capsule does, past the writer's mark, and stop short of its end.
const inset = 'ps-13 pe-4';

// EP-B53: the comments on a record, for every module. A comment is written in the capsule that
// leads the part, beside the writer's own mark; the comments follow, newest first, as plain text,
// a size smaller than the capsule and set in under it. More than two fold: the first shows, and
// the second dissolves into "Show more" (FoldMore).
export function EntityComments({ comments, canComment, submit, me, like, pin, maxPinned = 1 }: Props) {
    const t = useTranslations('common');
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
                    <span className="rounded-full bg-text/8 px-1.5 py-px text-[0.6875rem] font-medium tabular-nums">
                        {comments.length}
                    </span>
                )
            }
        >
            {canComment && <Composer submit={submit} me={me} />}
            {comments.length > 0 && (
                <ul className={cn('grid min-w-0 pt-3', inset)}>
                    {shown.map((comment) => (
                        <li key={comment.id} className="group/comment">
                            <Line
                                comment={comment}
                                like={canComment ? like : undefined}
                                pin={canComment ? pin : undefined}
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
                        <span className={inset}>
                            <Line comment={comments[SHOWN]!} brief={true} />
                        </span>
                    }
                />
            )}
        </RecordSection>
    );
}

function Initial({ name, small = false }: { name: string; small?: boolean }) {
    return (
        <span
            aria-hidden={true}
            className={cn(
                'flex shrink-0 items-center justify-center rounded-full bg-linear-to-b from-text/16 to-text/6 font-medium ring-1 ring-text/10',
                small ? 'size-6 text-[0.6875rem]' : 'size-8 text-[0.8125rem]',
            )}
        >
            {String.fromCodePoint(name.trim().codePointAt(0) ?? 0x2022)}
        </span>
    );
}

type LineProps = {
    comment: Comment;
    like?: Mark | undefined;
    pin?: Mark | undefined;
    /** The record's pins are all taken, this many: pinning this comment unpins the oldest, so it asks first. */
    replaces?: number;
    /** One line of the text, for the picture inside "Show more". */
    brief?: boolean;
};

// A comment is read, not operated: its mark, name and time are a size under the writer's own
// capsule above.
function Line({ comment, like, pin, replaces = 0, brief = false }: LineProps) {
    const t = useTranslations('common');
    const [busy, setBusy] = useState(false);
    const [asking, setAsking] = useState(false);

    // The page says what went wrong; the record is asked for again either way.
    const run = (mark: Mark, on: boolean) => {
        setBusy(true);
        void mark(comment, on)
            .catch(() => {})
            .finally(() => setBusy(false));
    };
    const format = useFormatter();
    const when = new Date(comment.created_at);
    const name = comment.author?.name ?? t('comments.formerMember');

    return (
        <span className={cn('flex min-w-0 gap-2.5', brief ? 'pb-2' : 'pb-3.5')}>
            <Initial name={name} small={true} />
            <span className="grid min-w-0 flex-1 gap-px">
                <span className="flex min-h-6 flex-wrap items-center gap-x-1.5">
                    <bdi className="text-[0.8125rem] font-medium">{name}</bdi>
                    <span aria-hidden={true} className="text-xs text-text-muted/50">
                        ·
                    </span>
                    <time
                        dateTime={comment.created_at}
                        title={format.dateTime(when, { dateStyle: 'medium', timeStyle: 'short' })}
                        className="text-[0.6875rem] text-text-muted/70"
                    >
                        {format.relativeTime(when, new Date())}
                    </time>
                    {!brief && (
                        <span className="ms-auto flex items-center gap-0.5 pointer-coarse:gap-5">
                            {(like || comment.likes > 0) && (
                                <button
                                    type="button"
                                    aria-pressed={comment.liked}
                                    aria-label={t('comments.like')}
                                    title={t('comments.like')}
                                    disabled={!like || busy}
                                    className={cn(
                                        mark,
                                        comment.liked ? 'text-accent' : 'text-text-muted',
                                        comment.likes === 0 && waits,
                                    )}
                                    onClick={() => like && run(like, !comment.liked)}
                                >
                                    <ThumbsUp
                                        aria-hidden={true}
                                        className="size-3.5"
                                        fill={comment.liked ? 'currentColor' : 'none'}
                                    />
                                    {comment.likes > 0 && <span className="tabular-nums">{comment.likes}</span>}
                                </button>
                            )}
                            {(pin || comment.pinned) && (
                                // A pin that would push another one out is not taken on one press:
                                // a small note beside the pin says so, and its button does it.
                                <Popover
                                    open={asking}
                                    onOpenChange={(next) => {
                                        if (next && pin && (comment.pinned || replaces === 0)) {
                                            run(pin, !comment.pinned);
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
                                                    mark,
                                                    comment.pinned ? 'text-text' : 'text-text-muted',
                                                    !comment.pinned && !asking && waits,
                                                )}
                                            />
                                        }
                                    >
                                        <Pin
                                            aria-hidden={true}
                                            className="size-3.5"
                                            fill={comment.pinned ? 'currentColor' : 'none'}
                                        />
                                    </PopoverTrigger>
                                    <PopoverContent side="bottom" align="end" className="grid w-64 gap-3 p-3.5">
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
                                                        run(pin, true);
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
                    )}
                </span>
                <span
                    dir="auto"
                    className={cn(
                        'text-[0.8125rem] leading-relaxed text-text/85',
                        brief ? 'truncate' : 'wrap-anywhere whitespace-pre-wrap',
                    )}
                >
                    {comment.body}
                </span>
            </span>
        </span>
    );
}

function Composer({ submit, me }: Pick<Props, 'submit' | 'me'>) {
    const t = useTranslations('common');
    const [draft, setDraft] = useState('');
    const [pending, setPending] = useState(false);
    const body = draft.trim();
    const counter = useId();
    const left = LIMIT - draft.length;
    const near = draft.length >= NEAR;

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

    return (
        <form
            className="flex min-w-0 items-end gap-3 px-2"
            onSubmit={(event) => {
                event.preventDefault();
                void post();
            }}
        >
            {me && (
                <span className="mb-1 flex">
                    <Initial name={me} />
                </span>
            )}
            <div className="flex min-w-0 flex-1 items-end gap-1 rounded-[1.25rem] bg-text/6 py-1 ps-3.5 pe-1 ring-1 ring-text/8 transition-colors focus-within:bg-text/9 focus-within:ring-text/20">
                <Textarea
                    value={draft}
                    rows={1}
                    maxLength={LIMIT}
                    aria-describedby={near ? counter : undefined}
                    enterKeyHint="send"
                    aria-label={t('comments.write')}
                    placeholder={t('comments.write')}
                    className="plaintext min-h-0 flex-1 resize-none border-transparent bg-transparent px-0 py-1 leading-6 focus-visible:border-transparent focus-visible:ring-0 dark:bg-transparent"
                    onChange={(event) => setDraft(event.target.value)}
                    onKeyDown={(event) => {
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
                {near && (
                    <span
                        id={counter}
                        className={cn(
                            'mb-2 shrink-0 px-1 text-[0.6875rem] font-medium tabular-nums',
                            left <= 20 ? 'text-danger' : 'text-text-muted',
                        )}
                    >
                        <span aria-hidden={true}>{left}</span>
                        <span className="sr-only">{t('comments.left', { count: left })}</span>
                    </span>
                )}
                {/* The way to post arrives with the first word, and is the only way on some touch keyboards. */}
                <Button
                    type="submit"
                    size="icon-sm"
                    aria-label={t('comments.post')}
                    disabled={body === '' || pending}
                    className={cn(
                        // The capsule keeps its height on touch: the button stays 32px, in a 44px invisible target.
                        'relative size-8 shrink-0 rounded-full transition-[opacity,scale] after:absolute after:-inset-1.5 motion-reduce:transition-none pointer-coarse:min-h-0 pointer-coarse:min-w-0',
                        body === '' && 'scale-75 opacity-0 disabled:opacity-0',
                    )}
                >
                    <ArrowUp aria-hidden={true} />
                </Button>
            </div>
        </form>
    );
}
