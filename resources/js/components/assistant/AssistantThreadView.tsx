import {
    Archive,
    ArchiveRestore,
    ArrowUp,
    AudioLines,
    ClockAlert,
    Ellipsis,
    EyeOff,
    RotateCcw,
    Square,
    Sun,
    Target,
    Trash2,
    X,
} from 'lucide-react';
import { useEffect, useRef, type FormEvent, type KeyboardEvent, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { cn } from '@/lib/cn';
import { Avatar } from '@/components/Avatar';
import { Button } from '@/components/Button';
import { Menu, MenuContent, MenuItem, MenuTrigger } from '@/components/Menu';
import type { Assignee } from '@/pages/tasks/types';

import { AssistantAvatar, type AssistantAvatarStyle } from './AssistantAvatar';
import { AssistantMarkdown } from './AssistantMarkdown';
import { AssistantProposalCard } from './AssistantProposalCard';
import { AssistantVisualCards } from './AssistantVisualCards';
import { CopyMessage } from './CopyMessage';
import { ToolActivityPill } from './ToolActivityPill';
import { CallSummaryCard } from './call/CallSummaryCard';
import { detectTextDirection } from './direction';
import type { AssistantProposalView, CitationRef, ContextPillView, ToolActivityStep, TurnView } from './types';

type Props = {
    dir: 'rtl' | 'ltr';
    /** ASST-B20: the chat is a phone's whole screen, with a header of its own over it. */
    fullScreen?: boolean;
    userName?: string | undefined;
    assistantAvatar?: AssistantAvatarStyle | undefined;
    assistantName?: string | null | undefined;
    turns: TurnView[];
    context: ContextPillView | null;
    draft: string;
    onDraftChange: (value: string) => void;
    streaming: boolean;
    streamingText: string;
    streamingSteps: ToolActivityStep[];
    errorMessage: string | null;
    canRetry: boolean;
    onSend: (message: string) => void;
    onStop: () => void;
    /** ASST-C02: starts a voice call in this chat. Left out where there are none. */
    onCall?: (() => void) | undefined;
    onRetry: () => void;
    onDismissContext?: () => void;
    onOpenCitation: (citation: CitationRef, trigger: HTMLElement) => void;
    scrollContainerRef?: React.RefObject<HTMLDivElement | null>;
    composerRef?: React.RefObject<HTMLTextAreaElement | null>;
    temporary?: boolean | undefined;
    onExitTemporary?: (() => void) | undefined;
    threadTitle?: string | null | undefined;
    isArchived?: boolean | undefined;
    isTrashed?: boolean | undefined;
    /** Stands before the thread's own actions, and in a new conversation too. */
    headerAction?: ReactNode;
    onToggleArchive?: (() => void) | undefined;
    onTrash?: (() => void) | undefined;
    onRestore?: (() => void) | undefined;
    onForceDelete?: (() => void) | undefined;
    assignees?: Assignee[] | undefined;
    today: string;
    busyProposalIds?: ReadonlySet<string> | undefined;
    busyApplyAllTurnId?: string | null | undefined;
    onApplyProposal?: ((proposal: AssistantProposalView, edits?: Record<string, unknown>) => void) | undefined;
    onDiscardProposal?: ((proposal: AssistantProposalView) => void) | undefined;
    onApplyAllProposals?: ((turnId: string, editsById: Record<string, Record<string, unknown>>) => void) | undefined;
};

const STARTER_KEYS = ['starterBriefing', 'starterKpis', 'starterOverdue'] as const;
const PHONE_STARTERS = [
    { ask: 'starterBriefing', label: 'starterBriefingShort', icon: Sun },
    { ask: 'starterOverdue', label: 'starterOverdueShort', icon: ClockAlert },
    { ask: 'starterKpis', label: 'starterKpisShort', icon: Target },
] as const;

/** ASST-B04, ASST-B06, ASST-B07: calm, uncluttered Executive Assistant thread viewport + composer (ADR 0085). */
export function AssistantThreadView({
    dir,
    fullScreen = false,
    userName,
    assistantAvatar = 'classic',
    assistantName,
    turns: allTurns,
    context,
    draft,
    onDraftChange,
    streaming,
    streamingText,
    streamingSteps,
    errorMessage,
    canRetry,
    onSend,
    onStop,
    onCall,
    onRetry,
    onDismissContext,
    onOpenCitation,
    scrollContainerRef,
    composerRef,
    temporary = false,
    onExitTemporary,
    threadTitle,
    isArchived = false,
    isTrashed = false,
    headerAction,
    onToggleArchive,
    onTrash,
    onRestore,
    onForceDelete,
    assignees,
    today,
    busyProposalIds,
    busyApplyAllTurnId,
    onApplyProposal,
    onDiscardProposal,
    onApplyAllProposals,
}: Props) {
    const t = useTranslations('assistant');
    const c = useTranslations('common');
    const internalScrollRef = useRef<HTMLDivElement | null>(null);
    const listRef = scrollContainerRef ?? internalScrollRef;
    const placed = useRef<number | null>(null);
    // A call still going on, or cut off a moment ago, has no card yet.
    const turns = allTurns.filter((turn) => turn.role !== 'call_summary' || turn.call);
    const lastTurn = turns.at(-1)?.id;

    // ASST-B04: the newest message is followed down until an answer's first line reaches the top. It is read from
    // there, so the rest is written below, and a reader who scrolls on is left alone.
    useEffect(() => {
        const list = listRef.current;
        const messages = [...(list?.querySelectorAll<HTMLElement>('[data-role]') ?? [])];
        const newest = messages.at(-1);
        if (!list || !newest) return;
        // ASST-B20: a phone keeps the question in sight over its answer.
        const first = (fullScreen && newest.dataset.role === 'assistant' && messages.at(-2)) || newest;

        const end = list.scrollHeight - list.clientHeight;
        const start = first.getBoundingClientRect().top - list.getBoundingClientRect().top + list.scrollTop - 16;
        const place = newest.dataset.role === 'assistant' && !errorMessage ? Math.min(start, end) : end;
        if (placed.current !== null && Math.abs(placed.current - place) < 2) return;
        placed.current = place;
        list.scrollTop = place;
    }, [listRef, fullScreen, lastTurn, streaming, streamingText, streamingSteps.length, errorMessage]);

    const handleSubmit = (event: FormEvent) => {
        event.preventDefault();
        const trimmed = draft.trim();
        if (!trimmed || streaming) return;
        onSend(trimmed);
    };

    const handleKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
        if (event.key === 'Enter' && !event.shiftKey) {
            event.preventDefault();
            const trimmed = draft.trim();
            if (!trimmed || streaming) return;
            onSend(trimmed);
        }
    };

    const streamingCitations = streamingSteps.flatMap((step) => step.records);
    const composerPlaceholder = assistantName
        ? t('composerPlaceholderNamed', { name: assistantName })
        : t('composerPlaceholder');

    const empty = turns.length === 0 && !streaming && !errorMessage;
    const firstName = userName?.trim().split(/\s+/)[0];
    const hasThreadActions = !temporary && Boolean(onToggleArchive || onTrash || onRestore || onForceDelete);

    return (
        <div className="@container flex min-h-0 flex-1 flex-col overflow-hidden">
            {(hasThreadActions || headerAction) && (
                <header className="flex max-lg:hidden shrink-0 items-center justify-between gap-3 border-b border-border/40 py-2.5 ps-5 pe-2.5 @xl:ps-8">
                    <div className="flex min-w-0 items-center gap-2">
                        <h2 className="truncate text-sm font-medium text-text">
                            {hasThreadActions ? threadTitle || t('untitledThread') : t('newConversation')}
                        </h2>
                        {isArchived && !isTrashed && (
                            <span className="shrink-0 rounded-full bg-text/[0.06] px-2 py-0.5 text-[11px] font-medium text-text-muted">
                                {t('archivedBadge')}
                            </span>
                        )}
                        {isTrashed && (
                            <span className="shrink-0 rounded-full bg-danger/10 px-2 py-0.5 text-[11px] font-medium text-danger">
                                {t('trashedBadge')}
                            </span>
                        )}
                    </div>
                    <div className="flex shrink-0 items-center gap-1">
                        {headerAction}
                        {isTrashed ? (
                            <>
                                {onRestore && (
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        onClick={onRestore}
                                        className="h-8 pointer-coarse:h-11 gap-1.5 px-2.5 text-xs text-text-muted hover:text-text"
                                    >
                                        <RotateCcw className="size-3.5" aria-hidden={true} />
                                        <span>{t('restore')}</span>
                                    </Button>
                                )}
                                {onForceDelete && (
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        onClick={onForceDelete}
                                        className="h-8 pointer-coarse:h-11 gap-1.5 px-2.5 text-xs text-danger hover:bg-danger/10 hover:text-danger"
                                    >
                                        <Trash2 className="size-3.5" aria-hidden={true} />
                                        <span>{t('deleteForever')}</span>
                                    </Button>
                                )}
                            </>
                        ) : (
                            (onToggleArchive || onTrash) && (
                                <Menu>
                                    <MenuTrigger
                                        render={
                                            <Button
                                                variant="ghost"
                                                size="icon-sm"
                                                className="rounded-full pointer-coarse:size-11"
                                                aria-label={c('moreActions')}
                                            />
                                        }
                                    >
                                        <Ellipsis className="size-4" />
                                    </MenuTrigger>
                                    <MenuContent>
                                        {onToggleArchive && (
                                            <MenuItem onClick={onToggleArchive}>
                                                {isArchived ? (
                                                    <ArchiveRestore aria-hidden={true} />
                                                ) : (
                                                    <Archive aria-hidden={true} />
                                                )}
                                                {isArchived ? t('unarchive') : t('archive')}
                                            </MenuItem>
                                        )}
                                        {onTrash && (
                                            <MenuItem tone="danger" onClick={onTrash}>
                                                <Trash2 aria-hidden={true} />
                                                {t('deleteConversation')}
                                            </MenuItem>
                                        )}
                                    </MenuContent>
                                </Menu>
                            )
                        )}
                    </div>
                </header>
            )}

            {temporary && (
                <div
                    role="status"
                    className="flex shrink-0 items-center justify-center border-b border-border/40 bg-text/[0.025] px-5 py-2.5 @xl:px-8"
                >
                    <div className="flex w-full max-w-3xl items-center justify-between gap-3 text-xs text-text-muted">
                        <span className="flex min-w-0 items-center gap-2">
                            <EyeOff className="size-3.5 shrink-0 text-text-faint" aria-hidden={true} />
                            <span className="truncate">{t('temporaryBanner')}</span>
                        </span>
                        {onExitTemporary && (
                            <button
                                type="button"
                                onClick={onExitTemporary}
                                className="shrink-0 cursor-pointer rounded-lg px-2 py-1 pointer-coarse:min-h-11 text-xs font-medium text-text-muted transition-colors hover:bg-text/[0.06] hover:text-text focus-visible:outline-2 focus-visible:outline-accent"
                            >
                                {t('temporaryExit')}
                            </button>
                        )}
                    </div>
                </div>
            )}

            {context && !temporary && (
                <div className="flex shrink-0 items-center justify-center border-b border-border/40 px-6 py-2.5">
                    <div className="flex w-full max-w-3xl items-center">
                        <span className="inline-flex max-w-full items-center gap-1.5 rounded-full border border-accent/25 bg-accent/10 px-3 py-1 text-xs font-medium text-accent">
                            <span className="truncate">{t('contextPrefix', { label: context.title })}</span>
                            {onDismissContext && (
                                <button
                                    type="button"
                                    aria-label={t('removeContext')}
                                    onClick={onDismissContext}
                                    className="relative rounded-full p-0.5 opacity-80 pointer-coarse:after:absolute pointer-coarse:after:-inset-3.5 transition-colors hover:bg-accent/20 hover:opacity-100 focus-visible:outline-2 focus-visible:outline-accent"
                                >
                                    <X className="size-3" aria-hidden={true} />
                                </button>
                            )}
                        </span>
                    </div>
                </div>
            )}

            <div ref={listRef} data-chat-list={true} className="min-h-0 flex-1 overflow-y-auto px-5 py-7 @xl:px-8">
                {empty && fullScreen && !temporary ? (
                    <div className="flex h-full flex-col items-center justify-center gap-5 text-center">
                        <AssistantAvatar variant={assistantAvatar} size="lg" className="size-26" />
                        <div>
                            {firstName && (
                                <h2 className="text-2xl font-semibold">{t('helloName', { name: firstName })}</h2>
                            )}
                            <p className={firstName ? 'mt-1 text-base text-text-muted' : 'text-2xl font-semibold'}>
                                {t('emptyWelcomeTitle')}
                            </p>
                        </div>
                    </div>
                ) : empty ? (
                    <div className="mx-auto flex h-full max-w-xl flex-col items-center justify-center py-10 text-center">
                        {temporary ? (
                            <div className="mb-4 flex size-14 items-center justify-center rounded-full border border-border/60 bg-surface/80 text-text-muted">
                                <EyeOff className="size-6" strokeWidth={1.75} aria-hidden={true} />
                            </div>
                        ) : (
                            <AssistantAvatar variant={assistantAvatar} size="lg" className="mb-4 size-16" />
                        )}
                        <h2 className="text-lg font-semibold tracking-tight text-text">
                            {temporary ? t('temporaryWelcomeTitle') : assistantName || t('emptyWelcomeTitle')}
                        </h2>
                        <p className="mt-2 max-w-md text-sm leading-relaxed text-text-muted">
                            {temporary ? t('temporaryWelcomeBody') : t('emptyWelcomeBody')}
                        </p>
                        <div
                            className={cn(
                                'mt-6 flex flex-wrap items-center justify-center gap-2',
                                fullScreen && 'hidden',
                            )}
                        >
                            {STARTER_KEYS.map((key) => {
                                const prompt = t(key);
                                return (
                                    <button
                                        key={key}
                                        type="button"
                                        onClick={() => onSend(prompt)}
                                        className="cursor-pointer rounded-full border border-border/60 bg-surface/60 px-3.5 py-2 text-xs font-medium text-text-muted transition-colors pointer-coarse:min-h-11 hover:border-border hover:bg-surface hover:text-text focus-visible:outline-2 focus-visible:outline-accent"
                                    >
                                        {prompt}
                                    </button>
                                );
                            })}
                        </div>
                    </div>
                ) : (
                    <div dir={dir} className="mx-auto flex w-full max-w-3xl flex-col gap-8">
                        {turns.map((turn) => {
                            if (turn.role === 'call_summary') {
                                return (
                                    <div key={turn.id} data-role={turn.role}>
                                        <CallSummaryCard
                                            turn={turn}
                                            assistantName={assistantName}
                                            assignees={assignees}
                                            today={today}
                                            busyProposalIds={busyProposalIds}
                                            busyAll={busyApplyAllTurnId === turn.id}
                                            onApplyProposal={onApplyProposal}
                                            onDiscardProposal={onDiscardProposal}
                                            onApplyAllProposals={onApplyAllProposals}
                                            onOpenCitation={onOpenCitation}
                                        />
                                    </div>
                                );
                            }
                            const isUser = turn.role === 'user';
                            const msgDir = detectTextDirection(turn.content, dir);
                            return (
                                <div
                                    key={turn.id}
                                    data-role={turn.role}
                                    className={cn(
                                        'group/turn flex items-start gap-3.5',
                                        isUser && fullScreen ? 'justify-end' : 'justify-start',
                                    )}
                                >
                                    {isUser ? (
                                        <>
                                            {!fullScreen && (
                                                <div className="flex h-11 shrink-0 items-center">
                                                    <Avatar name={userName || t('title')} size="sm" />
                                                </div>
                                            )}
                                            <div
                                                className={cn(
                                                    'flex max-w-[85%] min-w-0 items-center gap-1.5',
                                                    fullScreen && 'flex-row-reverse',
                                                )}
                                            >
                                                <div
                                                    dir={msgDir}
                                                    className="min-h-11 min-w-0 rounded-2xl border border-accent/25 bg-accent/[0.11] px-4 py-2.5 text-[15px] leading-6 text-text dark:border-accent/25 dark:bg-accent/[0.14]"
                                                >
                                                    <p className="whitespace-pre-wrap">{turn.content}</p>
                                                </div>
                                                <CopyMessage turn={turn} />
                                            </div>
                                        </>
                                    ) : (
                                        <>
                                            {!fullScreen && (
                                                <div className="flex h-8 shrink-0 items-center">
                                                    <AssistantAvatar
                                                        variant={assistantAvatar}
                                                        size="sm"
                                                        alive={turn.id === lastTurn && !streaming}
                                                    />
                                                </div>
                                            )}
                                            <div className="min-w-0 flex-1 pt-0.5 text-[15px] leading-[1.75] text-text/95">
                                                <AssistantMarkdown
                                                    content={turn.content}
                                                    citations={turn.citations}
                                                    dir={msgDir}
                                                    onOpenCitation={onOpenCitation}
                                                />
                                                {turn.visuals && turn.visuals.length > 0 && (
                                                    <AssistantVisualCards
                                                        cards={turn.visuals}
                                                        note={turn.results_note}
                                                        onOpenCitation={onOpenCitation}
                                                    />
                                                )}
                                                {turn.proposals &&
                                                    turn.proposals.length > 0 &&
                                                    onApplyProposal &&
                                                    onDiscardProposal &&
                                                    onApplyAllProposals && (
                                                        <AssistantProposalCard
                                                            turnId={turn.id}
                                                            proposals={turn.proposals}
                                                            assignees={assignees}
                                                            today={today}
                                                            busyIds={busyProposalIds}
                                                            busyAll={busyApplyAllTurnId === turn.id}
                                                            onApply={onApplyProposal}
                                                            onDiscard={onDiscardProposal}
                                                            onApplyAll={onApplyAllProposals}
                                                            onOpenCitation={onOpenCitation}
                                                        />
                                                    )}
                                                {turn.status === 'stopped' && (
                                                    <p className="mt-2.5 text-xs text-text-muted">
                                                        {t('stoppedNotice')}
                                                    </p>
                                                )}
                                                <div className="-ms-2 mt-2 flex items-start gap-2">
                                                    <CopyMessage turn={turn} />
                                                    <ToolActivityPill
                                                        steps={turn.tool_activity}
                                                        onOpenCitation={onOpenCitation}
                                                    />
                                                </div>
                                            </div>
                                        </>
                                    )}
                                </div>
                            );
                        })}

                        {streaming && (
                            <div data-role="assistant" className="flex items-start justify-start gap-3.5">
                                <div className="flex h-8 shrink-0 items-center">
                                    <AssistantAvatar
                                        variant={assistantAvatar}
                                        size="sm"
                                        alive={true}
                                        searching={!streamingText}
                                    />
                                </div>
                                <div className="min-w-0 flex-1 pt-0.5 text-[15px] leading-[1.75] text-text/95">
                                    <ToolActivityPill
                                        steps={streamingSteps}
                                        onOpenCitation={onOpenCitation}
                                        active={true}
                                    />
                                    {streamingText ? (
                                        <AssistantMarkdown
                                            content={streamingText}
                                            citations={streamingCitations}
                                            dir={detectTextDirection(streamingText, dir)}
                                            onOpenCitation={onOpenCitation}
                                        />
                                    ) : (
                                        <p className="text-sm text-text-muted">{t('thinking')}</p>
                                    )}
                                </div>
                            </div>
                        )}

                        {errorMessage && (
                            <div
                                role="alert"
                                className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-danger/40 bg-danger/10 px-4 py-3 text-sm text-danger"
                            >
                                <span>{errorMessage}</span>
                                {canRetry && (
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="sm"
                                        className="pointer-coarse:h-11"
                                        onClick={onRetry}
                                    >
                                        <RotateCcw className="size-3.5" aria-hidden={true} />
                                        {t('retry')}
                                    </Button>
                                )}
                            </div>
                        )}
                    </div>
                )}
            </div>

            {isTrashed ? (
                <div className="shrink-0 border-t border-border/40 px-5 pt-3.5 pb-[max(14px,env(safe-area-inset-bottom))] text-center text-xs text-text-muted @xl:px-8">
                    {t('trashedReadOnlyHint')}
                    {fullScreen && onRestore && (
                        <Button type="button" variant="outline" className="mt-3 h-11 w-full" onClick={onRestore}>
                            <RotateCcw aria-hidden={true} />
                            {t('restore')}
                        </Button>
                    )}
                </div>
            ) : (
                <form
                    onSubmit={handleSubmit}
                    className="shrink-0 px-4 pt-2 pb-[max(14px,env(safe-area-inset-bottom))] @xl:px-8 lg:pb-5"
                >
                    {empty && fullScreen && (
                        <div className="mb-3 flex flex-wrap justify-center gap-2">
                            {PHONE_STARTERS.map(({ ask, label, icon: Icon }) => (
                                <button
                                    key={ask}
                                    type="button"
                                    aria-label={t(ask)}
                                    onClick={() => onSend(t(ask))}
                                    className="press-wash flex h-11 cursor-pointer items-center gap-2 rounded-full bg-text/[0.06] px-3.5 text-sm text-text outline-none focus-visible:ring-2 focus-visible:ring-accent"
                                >
                                    <Icon className="size-4 text-accent" strokeWidth={1.75} aria-hidden={true} />
                                    {t(label)}
                                </button>
                            ))}
                        </div>
                    )}
                    <div className="mx-auto flex w-full max-w-3xl items-end gap-2 rounded-2xl max-lg:rounded-[1.75rem] border border-border/70 bg-surface/90 p-2 ps-4 max-lg:ps-5 shadow-xs transition-colors focus-within:border-accent/55 focus-within:ring-2 focus-within:ring-accent/15 dark:bg-surface/80">
                        {/* iOS zooms the page into a field under 16px, and it then slides sideways. */}
                        <textarea
                            ref={composerRef}
                            rows={1}
                            value={draft}
                            onChange={(e) => onDraftChange(e.target.value)}
                            onKeyDown={handleKeyDown}
                            placeholder={composerPlaceholder}
                            aria-label={composerPlaceholder}
                            disabled={streaming}
                            className="min-h-[38px] max-h-36 flex-1 resize-none bg-transparent py-2 text-[15px] pointer-coarse:text-base leading-6 text-text placeholder:text-text-muted/80 focus:outline-none disabled:opacity-60"
                        />
                        {streaming ? (
                            <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                onClick={onStop}
                                className="h-9 pointer-coarse:h-11 shrink-0 rounded-xl px-3"
                            >
                                <Square className="size-3.5 fill-current" aria-hidden={true} />
                                {t('stop')}
                            </Button>
                        ) : onCall && !temporary && !draft.trim() ? (
                            <Button
                                type="button"
                                aria-label={t('callStart')}
                                title={t('callStart')}
                                onClick={onCall}
                                className="size-9 shrink-0 rounded-xl max-lg:size-11 max-lg:rounded-full bg-accent p-0 text-on-accent hover:bg-accent/90"
                            >
                                <AudioLines className="size-4.5" aria-hidden={true} />
                            </Button>
                        ) : (
                            <Button
                                type="submit"
                                disabled={!draft.trim()}
                                aria-label={t('send')}
                                className="size-9 shrink-0 rounded-xl max-lg:size-11 max-lg:rounded-full bg-accent p-0 text-on-accent hover:bg-accent/90 disabled:opacity-35"
                            >
                                <ArrowUp className="size-4" strokeWidth={2.2} aria-hidden={true} />
                            </Button>
                        )}
                    </div>
                </form>
            )}
        </div>
    );
}
