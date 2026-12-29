import { Head, Link, router, usePage } from '@inertiajs/react';
import { Archive, ArchiveRestore, Check, ChevronDown, MessageSquare, Pencil, Plus, Sparkles, X } from 'lucide-react';
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { CountCircle } from '@/components/CountCircle';
import { Dialog, DialogContent, DialogTitle } from '@/components/Dialog';
import { Input } from '@/components/Input';
import { AssistantThreadView } from '@/components/assistant/AssistantThreadView';
import { assistantFetchHeaders, streamAssistantMessage } from '@/components/assistant/stream';
import type {
    CitationRef,
    ThreadDetail,
    ThreadSummary,
    ToolActivityStep,
    TurnView,
} from '@/components/assistant/types';
import { useBreakpoint } from '@/entity/adapter/useBreakpoint';
import { AppShell, ShellTitle } from '@/layouts/AppShell';
import { cn } from '@/lib/cn';
import { useCount } from '@/lib/format';
import type { SharedProps } from '@/types/shared';

import { AssistantRecordPanel, type AssistantPanelContext, type AssistantPanelKind } from './AssistantRecordPanel';

type Props = {
    chat_enabled: boolean;
    voice_enabled: boolean;
    disabled_message: string | null;
    threads: ThreadSummary[];
    archived_threads: ThreadSummary[];
    active_thread: ThreadDetail | null;
    detail: Record<string, unknown> | null;
    detail_type: AssistantPanelKind | null;
    detail_context: AssistantPanelContext | null;
    attachable_tasks?: { id: string; title: string }[] | undefined;
    today: string;
} & Pick<SharedProps, 'user'>;

function replaceBrowserUrl(path: string) {
    const state: unknown = window.history.state;
    const page = (state as { page?: unknown } | null)?.page;
    window.history.replaceState(
        page && typeof page === 'object' ? { ...(state as object), page: { ...page, url: path } } : state,
        '',
        path,
    );
}

export default function AssistantIndex({
    chat_enabled,
    disabled_message,
    threads: initialThreads,
    archived_threads: initialArchived,
    active_thread: initialActive,
    detail,
    detail_type,
    detail_context,
    attachable_tasks,
    today,
    user,
}: Props) {
    const t = useTranslations('assistant');
    const c = useTranslations('common');
    const count = useCount();
    const desktop = useBreakpoint();
    const page = usePage<SharedProps>();
    const { dir, assistant_avatar, assistant_name } = page.props;
    const displayName = assistant_name || t('title');

    const [threads, setThreads] = useState<ThreadSummary[]>(initialThreads);
    const [archivedThreads, setArchivedThreads] = useState<ThreadSummary[]>(initialArchived);
    const [archivedOpen, setArchivedOpen] = useState(false);
    const [mobileRailOpen, setMobileRailOpen] = useState(false);
    const [activeThread, setActiveThread] = useState<ThreadDetail | null>(initialActive);

    const [draft, setDraft] = useState('');
    const [streaming, setStreaming] = useState(false);
    const [streamingText, setStreamingText] = useState('');
    const [streamingSteps, setStreamingSteps] = useState<ToolActivityStep[]>([]);
    const [errorMessage, setErrorMessage] = useState<string | null>(null);
    const [lastFailedPrompt, setLastFailedPrompt] = useState<string | null>(null);

    const [renamingId, setRenamingId] = useState<string | null>(null);
    const [renameValue, setRenameValue] = useState('');

    const [panelLoading, setPanelLoading] = useState(false);

    const abortRef = useRef<AbortController | null>(null);
    const scrollRef = useRef<HTMLDivElement | null>(null);
    const savedScrollTopRef = useRef<number>(0);
    const panelTriggerRef = useRef<HTMLElement | null>(null);
    const panelDirtyRef = useRef(false);
    const prevDetailRef = useRef<{ id: string | null; sig: string | null }>({ id: null, sig: null });
    const prevInitialActiveRef = useRef<ThreadDetail | null>(initialActive);

    const searchParams = new URL(page.url, 'http://assistant.invalid').searchParams;
    const urlPanelType = searchParams.get('panel_type');
    const urlPanelId = searchParams.get('panel');
    const panelOpen = Boolean(urlPanelType && urlPanelId);
    const panelKey = panelOpen ? `${urlPanelType}:${urlPanelId}` : null;

    // Only sync activeThread when Inertia actually delivers a fresh active_thread prop
    // (navigation or post-edit reload)—never overwrite client-side streamed turns when streaming ends.
    useEffect(() => {
        if (initialActive !== prevInitialActiveRef.current) {
            prevInitialActiveRef.current = initialActive;
            setActiveThread(initialActive);
        }
    }, [initialActive]);

    // Detect in-place edits inside the native record slide-over so closing refreshes visual chat cards.
    useEffect(() => {
        const currentId = detail && typeof detail.id === 'string' ? detail.id : null;
        const currentSig = detail ? JSON.stringify(detail) : null;
        if (currentId && prevDetailRef.current.id === currentId && prevDetailRef.current.sig !== currentSig) {
            panelDirtyRef.current = true;
        }
        prevDetailRef.current = { id: currentId, sig: currentSig };
    }, [detail]);

    const handleNewConversation = useCallback(async () => {
        abortRef.current?.abort();
        setStreaming(false);
        setStreamingText('');
        setStreamingSteps([]);
        setErrorMessage(null);
        setLastFailedPrompt(null);
        setMobileRailOpen(false);

        const res = await fetch('/api/v1/assistant/threads', {
            method: 'POST',
            headers: assistantFetchHeaders(),
            body: JSON.stringify({}),
        });
        if (!res.ok) return;
        const payload = (await res.json()) as { thread: ThreadSummary };
        const created: ThreadDetail = { ...payload.thread, turns: [] };
        setThreads((prev) => [payload.thread, ...prev.filter((item) => item.id !== payload.thread.id)]);
        setActiveThread(created);
        replaceBrowserUrl(`/assistant/${created.id}`);
    }, []);

    const ensureThread = useCallback(async (): Promise<ThreadDetail | null> => {
        if (activeThread) return activeThread;
        const res = await fetch('/api/v1/assistant/threads', {
            method: 'POST',
            headers: assistantFetchHeaders(),
            body: JSON.stringify({}),
        });
        if (!res.ok) {
            const payload = (await res.json().catch(() => ({}))) as { message?: string };
            setErrorMessage(payload.message ?? t('networkError'));
            return null;
        }
        const payload = (await res.json()) as { thread: ThreadSummary };
        const created: ThreadDetail = { ...payload.thread, turns: [] };
        setThreads((prev) => [payload.thread, ...prev.filter((item) => item.id !== payload.thread.id)]);
        setActiveThread(created);
        replaceBrowserUrl(`/assistant/${created.id}`);
        return created;
    }, [activeThread, t]);

    const sendPrompt = useCallback(
        async (message: string) => {
            const target = await ensureThread();
            if (!target) return;

            setDraft('');
            setErrorMessage(null);
            setLastFailedPrompt(null);
            setStreaming(true);
            setStreamingText('');
            setStreamingSteps([]);

            const optimisticUserId = `pending-${Date.now()}`;
            const optimisticUserTurn: TurnView = {
                id: optimisticUserId,
                role: 'user',
                content: message,
                status: 'completed',
                tool_activity: [],
                citations: [],
                created_at: new Date().toISOString(),
            };

            setActiveThread((prev) =>
                prev && prev.id === target.id
                    ? { ...prev, turns: [...prev.turns, optimisticUserTurn] }
                    : { ...target, turns: [...target.turns, optimisticUserTurn] },
            );

            const controller = new AbortController();
            abortRef.current = controller;
            let bufferedText = '';
            let bufferedSteps: ToolActivityStep[] = [];
            let finishedNormally = false;

            try {
                await streamAssistantMessage(
                    target.id,
                    message,
                    {
                        onTurnStart: ({ user_turn, thread_title }) => {
                            setActiveThread((prev) => {
                                if (!prev || prev.id !== target.id) return prev;
                                return {
                                    ...prev,
                                    title: thread_title || prev.title,
                                    turns: prev.turns.map((turn) => (turn.id === optimisticUserId ? user_turn : turn)),
                                };
                            });
                            setThreads((prev) =>
                                prev.map((item) =>
                                    item.id === target.id
                                        ? {
                                              ...item,
                                              title: thread_title || item.title,
                                              last_activity_at: new Date().toISOString(),
                                          }
                                        : item,
                                ),
                            );
                        },
                        onTextDelta: (delta) => {
                            bufferedText += delta;
                            setStreamingText(bufferedText);
                        },
                        onToolActivity: (steps) => {
                            bufferedSteps = steps;
                            setStreamingSteps(steps);
                        },
                        onDone: (turn) => {
                            finishedNormally = true;
                            setActiveThread((prev) =>
                                prev && prev.id === target.id ? { ...prev, turns: [...prev.turns, turn] } : prev,
                            );
                        },
                        onError: ({ message: serverMessage, code }) => {
                            finishedNormally = true;
                            setLastFailedPrompt(message);
                            if (serverMessage) {
                                setErrorMessage(serverMessage);
                            } else if (code === 'assistant_budget_reached') {
                                setErrorMessage(t('budgetReached'));
                            } else if (code === 'assistant_disabled') {
                                setErrorMessage(t('featureDisabled'));
                            } else {
                                setErrorMessage(t('networkError'));
                            }
                        },
                    },
                    controller.signal,
                );
            } catch (err) {
                if ((err as Error).name === 'AbortError') {
                    // ASST-B04: keep partial text in thread when user stops streaming.
                    if (bufferedText.trim() || bufferedSteps.length > 0) {
                        const stoppedTurn: TurnView = {
                            id: `stopped-${Date.now()}`,
                            role: 'assistant',
                            content: bufferedText,
                            status: 'stopped',
                            tool_activity: bufferedSteps,
                            citations: [],
                            created_at: new Date().toISOString(),
                        };
                        setActiveThread((prev) =>
                            prev && prev.id === target.id ? { ...prev, turns: [...prev.turns, stoppedTurn] } : prev,
                        );
                    }
                    finishedNormally = true;
                } else {
                    setLastFailedPrompt(message);
                    setErrorMessage(t('networkError'));
                }
            } finally {
                abortRef.current = null;
                setStreaming(false);
                setStreamingText('');
                setStreamingSteps([]);
                if (!finishedNormally && bufferedText.trim()) {
                    setLastFailedPrompt(message);
                    setErrorMessage(t('networkError'));
                }
            }
        },
        [ensureThread, t],
    );

    const handleStop = useCallback(() => {
        abortRef.current?.abort();
    }, []);

    const handleRetry = useCallback(() => {
        if (!lastFailedPrompt) return;
        const prompt = lastFailedPrompt;
        setLastFailedPrompt(null);
        void sendPrompt(prompt);
    }, [lastFailedPrompt, sendPrompt]);

    const handleDismissContext = useCallback(async () => {
        if (!activeThread) return;
        const res = await fetch(`/api/v1/assistant/threads/${activeThread.id}`, {
            method: 'PATCH',
            headers: assistantFetchHeaders(),
            body: JSON.stringify({ clear_context: true }),
        });
        if (!res.ok) return;
        setActiveThread((prev) => (prev ? { ...prev, context: null } : prev));
        setThreads((prev) => prev.map((item) => (item.id === activeThread.id ? { ...item, context: null } : item)));
    }, [activeThread]);

    const handleSaveRename = useCallback(
        async (threadId: string) => {
            const trimmed = renameValue.trim();
            if (!trimmed) {
                setRenamingId(null);
                return;
            }
            const res = await fetch(`/api/v1/assistant/threads/${threadId}`, {
                method: 'PATCH',
                headers: assistantFetchHeaders(),
                body: JSON.stringify({ title: trimmed }),
            });
            if (res.ok) {
                setThreads((prev) => prev.map((item) => (item.id === threadId ? { ...item, title: trimmed } : item)));
                setArchivedThreads((prev) =>
                    prev.map((item) => (item.id === threadId ? { ...item, title: trimmed } : item)),
                );
                setActiveThread((prev) => (prev && prev.id === threadId ? { ...prev, title: trimmed } : prev));
            }
            setRenamingId(null);
        },
        [renameValue],
    );

    const handleToggleArchive = useCallback(async (thread: ThreadSummary, archive: boolean) => {
        const res = await fetch(`/api/v1/assistant/threads/${thread.id}/archive`, {
            method: archive ? 'POST' : 'DELETE',
            headers: assistantFetchHeaders(),
        });
        if (!res.ok) return;
        const payload = (await res.json()) as { archived_at: string | null };
        const updated: ThreadSummary = { ...thread, archived_at: payload.archived_at };
        if (archive) {
            setThreads((prev) => prev.filter((item) => item.id !== thread.id));
            setArchivedThreads((prev) => [updated, ...prev.filter((item) => item.id !== thread.id)]);
        } else {
            setArchivedThreads((prev) => prev.filter((item) => item.id !== thread.id));
            setThreads((prev) => [updated, ...prev.filter((item) => item.id !== thread.id)]);
        }
        setActiveThread((prev) =>
            prev && prev.id === thread.id ? { ...prev, archived_at: payload.archived_at } : prev,
        );
    }, []);

    const handleOpenCitation = useCallback((citation: CitationRef, trigger: HTMLElement) => {
        savedScrollTopRef.current = scrollRef.current?.scrollTop ?? 0;
        panelTriggerRef.current = trigger;
        panelDirtyRef.current = false;

        const target = new URL(window.location.href);
        target.searchParams.set('panel_type', citation.entity_type);
        target.searchParams.set('panel', citation.id);
        target.searchParams.delete('focus');

        setPanelLoading(true);
        router.visit(`${target.pathname}${target.search}`, {
            only: ['detail', 'detail_type', 'detail_context', 'today'],
            preserveState: true,
            preserveScroll: true,
            replace: false,
            onFinish: () => setPanelLoading(false),
        });
    }, []);

    const handleClosePanel = useCallback(() => {
        const target = new URL(window.location.href);
        target.searchParams.delete('panel_type');
        target.searchParams.delete('panel');
        target.searchParams.delete('focus');

        const shouldRefreshThread = panelDirtyRef.current;
        panelDirtyRef.current = false;

        router.visit(`${target.pathname}${target.search}`, {
            only: shouldRefreshThread
                ? ['detail', 'detail_type', 'detail_context', 'active_thread']
                : ['detail', 'detail_type', 'detail_context'],
            preserveState: true,
            preserveScroll: true,
            replace: false,
            onFinish: () => {
                requestAnimationFrame(() => {
                    if (scrollRef.current) {
                        scrollRef.current.scrollTop = savedScrollTopRef.current;
                    }
                    panelTriggerRef.current?.focus();
                });
            },
        });
    }, []);

    const renderThreadRow = (thread: ThreadSummary, onSelect?: () => void) => {
        const selected = activeThread?.id === thread.id;
        const isRenaming = renamingId === thread.id;

        if (isRenaming) {
            return (
                <li key={thread.id} className="flex items-center gap-1 rounded-xl bg-[var(--nav-hover)] px-2 py-1.5">
                    <Input
                        value={renameValue}
                        onChange={(e) => setRenameValue(e.target.value)}
                        aria-label={t('renamePrompt')}
                        className="h-8 text-xs"
                        onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                                void handleSaveRename(thread.id);
                            } else if (e.key === 'Escape') {
                                setRenamingId(null);
                            }
                        }}
                    />
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        aria-label={c('save')}
                        onClick={() => void handleSaveRename(thread.id)}
                        className="size-7 shrink-0"
                    >
                        <Check className="size-3.5" aria-hidden={true} />
                    </Button>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        aria-label={c('cancel')}
                        onClick={() => setRenamingId(null)}
                        className="size-7 shrink-0"
                    >
                        <X className="size-3.5" aria-hidden={true} />
                    </Button>
                </li>
            );
        }

        return (
            <li
                key={thread.id}
                className={cn(
                    'group flex min-h-10 items-center gap-1 rounded-xl border border-transparent px-2.5 text-nav font-medium text-text-muted transition-colors hover:bg-[var(--nav-hover)] hover:text-text',
                    selected && 'bg-[var(--nav-selected)] text-accent hover:bg-[var(--nav-selected)]',
                )}
            >
                <Link
                    href={`/assistant/${thread.id}`}
                    aria-current={selected ? 'page' : undefined}
                    onClick={onSelect}
                    className="flex min-h-10 min-w-0 flex-1 items-center gap-2.5 py-1.5 text-start outline-none"
                >
                    <MessageSquare
                        className={cn('size-4 shrink-0', selected ? 'text-accent' : 'text-text-faint')}
                        strokeWidth={1.75}
                        aria-hidden={true}
                    />
                    <span className="min-w-0 flex-1 truncate">{thread.title || t('untitledThread')}</span>
                </Link>
                <div className="flex shrink-0 items-center gap-0.5 opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100 pointer-coarse:opacity-100">
                    <button
                        type="button"
                        aria-label={t('rename')}
                        onClick={() => {
                            setRenamingId(thread.id);
                            setRenameValue(thread.title);
                        }}
                        className="rounded-lg p-1 text-text-muted transition-colors hover:bg-text/10 hover:text-text"
                    >
                        <Pencil className="size-3.5" aria-hidden={true} />
                    </button>
                    <button
                        type="button"
                        aria-label={thread.archived_at ? t('unarchive') : t('archive')}
                        onClick={() => void handleToggleArchive(thread, !thread.archived_at)}
                        className="rounded-lg p-1 text-text-muted transition-colors hover:bg-text/10 hover:text-text"
                    >
                        {thread.archived_at ? (
                            <ArchiveRestore className="size-3.5" aria-hidden={true} />
                        ) : (
                            <Archive className="size-3.5" aria-hidden={true} />
                        )}
                    </button>
                </div>
            </li>
        );
    };

    const renderRailList = (onSelect?: () => void) => (
        <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
            <Button className="create-action mb-2 w-full shrink-0" onClick={handleNewConversation}>
                <Plus aria-hidden={true} />
                <span>{t('newConversation')}</span>
            </Button>

            <div className="min-h-0 flex-1 overflow-y-auto pt-1">
                <div className="mb-1 flex items-center justify-between px-3">
                    <h2 className="text-meta font-medium text-text-faint">{t('conversations')}</h2>
                    <CountCircle className={cn(threads.length === 0 ? 'bg-transparent' : 'bg-text/[0.06]')}>
                        {count(threads.length)}
                    </CountCircle>
                </div>

                {threads.length === 0 ? (
                    <p className="px-3 py-4 text-xs text-text-muted">{t('emptyThreads')}</p>
                ) : (
                    <ul className="grid gap-0.5">{threads.map((thread) => renderThreadRow(thread, onSelect))}</ul>
                )}

                {archivedThreads.length > 0 && (
                    <div className="mt-2.5 border-t border-border/50 pt-3">
                        <button
                            type="button"
                            aria-expanded={archivedOpen}
                            onClick={() => setArchivedOpen((prev) => !prev)}
                            className="mb-1 flex w-full items-center justify-between gap-2 rounded-lg px-3 py-1 text-meta font-medium text-text-faint transition-colors hover:text-text"
                        >
                            <span className="flex items-center gap-1.5">
                                <Archive className="size-3.5" aria-hidden={true} />
                                {t('archivedConversations')}
                            </span>
                            <span className="flex items-center gap-1.5">
                                <CountCircle className="bg-text/[0.06]">{count(archivedThreads.length)}</CountCircle>
                                <ChevronDown
                                    className={cn('size-3.5 transition-transform', archivedOpen && 'rotate-180')}
                                    aria-hidden={true}
                                />
                            </span>
                        </button>
                        {archivedOpen && (
                            <ul className="grid gap-0.5">
                                {archivedThreads.map((thread) => renderThreadRow(thread, onSelect))}
                            </ul>
                        )}
                    </div>
                )}
            </div>
        </div>
    );

    return (
        <>
            <Head title={displayName} />
            <ShellTitle>{displayName}</ShellTitle>

            {!chat_enabled ? (
                <div className="mx-auto flex max-w-md flex-col items-center justify-center px-6 py-20 text-center">
                    <div className="mb-4 flex size-12 items-center justify-center rounded-2xl border border-border/60 bg-surface/60">
                        <Sparkles className="size-6 text-text-muted" aria-hidden={true} />
                    </div>
                    <h2 className="text-base font-semibold text-text">{t('title')}</h2>
                    <p role="status" className="mt-2 text-sm text-text-muted">
                        {disabled_message ?? t('featureDisabled')}
                    </p>
                </div>
            ) : (
                <div className="flex h-full min-h-0 flex-col gap-3 px-4 py-3 lg:flex-row lg:gap-5 lg:p-0 lg:ps-6 lg:pe-6">
                    {/* Mobile conversation picker matching AdminLayout's mobile nav button + sheet */}
                    <div className="shrink-0 lg:hidden">
                        <button
                            type="button"
                            aria-expanded={mobileRailOpen}
                            onClick={() => setMobileRailOpen(true)}
                            className="press-wash entity-surface flex h-11 w-full items-center justify-between gap-2.5 rounded-2xl border border-border/60 bg-bg/50 px-3.5 text-sm font-medium text-text transition-colors hover:bg-text/[0.04]"
                        >
                            <span className="flex min-w-0 items-center gap-2.5">
                                <MessageSquare className="size-5 shrink-0 text-accent" strokeWidth={1.75} aria-hidden />
                                <span className="truncate">{activeThread?.title || t('conversations')}</span>
                            </span>
                            <ChevronDown className="size-5 shrink-0 text-text-muted" aria-hidden />
                        </button>
                        <Dialog open={mobileRailOpen} onOpenChange={setMobileRailOpen}>
                            <DialogContent
                                sheet={true}
                                closeLabel={c('close')}
                                className="max-h-[82dvh] overflow-y-auto"
                            >
                                <DialogTitle>{t('conversations')}</DialogTitle>
                                {renderRailList(() => setMobileRailOpen(false))}
                            </DialogContent>
                        </Dialog>
                    </div>

                    {/* Desktop floating conversations rail matching AdminNav / EntityViews */}
                    <nav
                        aria-label={t('conversations')}
                        className="entity-rail my-4 hidden w-60 shrink-0 flex-col overflow-hidden rounded-[20px] border border-border/60 bg-bg/50 p-3 lg:flex"
                    >
                        {renderRailList()}
                    </nav>

                    {/* Main conversation surface fitted cleanly inside the shell viewport */}
                    <section className="entity-surface flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded-[20px] border border-border/60 bg-bg/50 lg:my-4">
                        <AssistantThreadView
                            dir={dir}
                            userName={user?.name}
                            assistantAvatar={assistant_avatar}
                            assistantName={assistant_name}
                            turns={activeThread?.turns ?? []}
                            context={activeThread?.context ?? null}
                            draft={draft}
                            onDraftChange={setDraft}
                            streaming={streaming}
                            streamingText={streamingText}
                            streamingSteps={streamingSteps}
                            errorMessage={errorMessage}
                            canRetry={Boolean(lastFailedPrompt)}
                            onSend={(msg) => void sendPrompt(msg)}
                            onStop={handleStop}
                            onRetry={handleRetry}
                            onDismissContext={activeThread?.context ? () => void handleDismissContext() : undefined}
                            onOpenCitation={(citation, trigger) => handleOpenCitation(citation, trigger)}
                            scrollContainerRef={scrollRef}
                        />
                    </section>

                    {/* Native Enan entity slide-over reusing KpiDetail, TaskDetail, NoteDetail, CommitteeDetail & PersonDetail */}
                    <AssistantRecordPanel
                        open={panelOpen}
                        panelKey={panelKey}
                        loading={panelLoading}
                        desktop={desktop}
                        detailType={detail_type}
                        detail={detail}
                        context={detail_context}
                        attachableTasks={attachable_tasks}
                        today={today}
                        me={user?.name}
                        close={handleClosePanel}
                    />
                </div>
            )}
        </>
    );
}

AssistantIndex.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;
