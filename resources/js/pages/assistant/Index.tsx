import { Head, Link, router, usePage } from '@inertiajs/react';
import {
    Archive,
    ArrowLeft,
    ArchiveRestore,
    Check,
    ChevronDown,
    Ellipsis,
    EyeOff,
    MessageSquare,
    Pencil,
    Plus,
    RotateCcw,
    Search,
    Sparkles,
    Trash2,
    X,
} from 'lucide-react';
import {
    useCallback,
    useEffect,
    useMemo,
    useRef,
    useState,
    type MouseEvent as ReactMouseEvent,
    type PointerEvent as ReactPointerEvent,
    type ReactNode,
} from 'react';
import { createPortal } from 'react-dom';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Dialog, DialogContent, DialogTitle } from '@/components/Dialog';
import { Input } from '@/components/Input';
import { Menu, MenuContent, MenuItem, MenuTrigger } from '@/components/Menu';
import { useNotice, useUndoToast } from '@/components/Toast';
import { AssistantThreadView } from '@/components/assistant/AssistantThreadView';
import {
    assistantFetchHeaders,
    type StreamCallbacks,
    streamAssistantMessage,
    streamTemporaryAssistantMessage,
    type TemporaryHistoryItem,
} from '@/components/assistant/stream';
import { groupThreads } from '@/components/assistant/thread-groups';
import type {
    AssistantProposalView,
    CitationRef,
    ThreadDetail,
    ThreadSummary,
    ToolActivityStep,
    TurnView,
} from '@/components/assistant/types';
import { useBreakpoint } from '@/entity/adapter/useBreakpoint';
import { still } from '@/entity/core/use-slide';
import { AppShell, ShellTitle } from '@/layouts/AppShell';
import { cn } from '@/lib/cn';
import { useCount } from '@/lib/format';
import type { SharedProps } from '@/types/shared';
import type { Assignee } from '@/pages/tasks/types';

import { AssistantRecordPanel, type AssistantPanelContext, type AssistantPanelKind } from './AssistantRecordPanel';

type Props = {
    chat_enabled: boolean;
    disabled_message: string | null;
    threads: ThreadSummary[];
    archived_threads: ThreadSummary[];
    trashed_threads: ThreadSummary[];
    assignees?: Assignee[] | undefined;
    active_thread: ThreadDetail | null;
    detail: Record<string, unknown> | null;
    detail_type: AssistantPanelKind | null;
    detail_context: AssistantPanelContext | null;
    attachable_tasks?: { id: string; title: string }[] | undefined;
    today: string;
} & Pick<SharedProps, 'user'>;

type DropTargetKind = 'archive' | 'trash';

type FloatingDrag = {
    thread: ThreadSummary;
    originX: number;
    originY: number;
    width: number;
    height: number;
    x: number;
    y: number;
    /** Where in the card it was picked up, so it shrinks toward the pointer over a target. */
    grab?: { x: number; y: number };
    overTarget: DropTargetKind | null;
    settling: 'none' | 'return' | DropTargetKind;
};

const DRAG_ACTIVATION_PX = 6;
const DROP_MAGNET_PX = 10;
const SPRING_EASE = 'cubic-bezier(0.22, 1, 0.36, 1)';

/** Set by the Assistant page on screen: shows the chats as they were last read. */
let showChats: (() => void) | undefined;

/** Reads the open chat and the lists again, for whichever Assistant page is on screen by now. */
function readChats() {
    if (!window.location.pathname.startsWith('/assistant')) return;
    router.reload({
        only: ['active_thread', 'threads', 'archived_threads', 'trashed_threads'],
        // Inertia keeps its old copy of equal data, so after an Undo the page would not hear of it.
        onSuccess: () => showChats?.(),
    });
}

function replaceBrowserUrl(path: string) {
    const state: unknown = window.history.state;
    const page = (state as { page?: unknown } | null)?.page;
    window.history.replaceState(
        page && typeof page === 'object' ? { ...(state as object), page: { ...page, url: path } } : state,
        '',
        path,
    );
}

/** The page a reply is shown on. */
type ReplyView = {
    progress: (reply: Reply) => void;
    turns: (threadId: string | null, change: (turns: TurnView[]) => TurnView[]) => void;
    fail: (failed: NonNullable<Reply['failed']>) => void;
    end: () => void;
};

/** ASST-B04: one reply, from the question to its end. */
type Reply = {
    controller: AbortController;
    threadId: string | null;
    text: string;
    steps: ToolActivityStep[];
    turn?: TurnView;
    failed?: { prompt: string; reason: string };
    /** Nothing while its chat is not on screen. */
    view: ReplyView | null;
};

/**
 * Replies of saved chats still being written, or that ended out of sight. Opening another chat builds the page anew,
 * so they are kept outside it.
 */
const replies = new Map<string, Reply>();

/** The page may have been read after the answer was saved and before it said so. */
const withAnswer = (turns: TurnView[], answer: TurnView) =>
    turns.some((turn) => turn.id === answer.id) ? turns : [...turns, answer];

/** The longest message the server takes back as part of a temporary chat. */
const MAX_HISTORY_CHARS = 8000;

/** Never ends in half an emoji, which the server cannot read. */
const cutText = (text: string, limit: number) => text.slice(0, limit).replace(/[\uD800-\uDBFF]$/, '');

/** ASST-B04: a question asked again before it was answered takes the place of the first. */
const beforeAsking = (turns: TurnView[], question: string) => {
    // An answer that broke off gives way with it.
    const before = turns.at(-1)?.status === 'failed' ? turns.slice(0, -1) : turns;
    const last = before.at(-1);

    return last?.role === 'user' && last.content === question ? before.slice(0, -1) : turns;
};

export default function AssistantIndex({
    chat_enabled,
    disabled_message,
    threads: initialThreads,
    archived_threads: initialArchived,
    trashed_threads: initialTrashed,
    assignees = [],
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
    const undoToast = useUndoToast();
    const notice = useNotice();
    const page = usePage<SharedProps>();
    const { dir, assistant_avatar, assistant_name } = page.props;
    const displayName = assistant_name || t('title');

    const [threads, setThreads] = useState<ThreadSummary[]>(initialThreads);
    const [archivedThreads, setArchivedThreads] = useState<ThreadSummary[]>(initialArchived);
    const [trashedThreads, setTrashedThreads] = useState<ThreadSummary[]>(initialTrashed);
    const [railView, setRailView] = useState<'conversations' | 'archived' | 'trash'>('conversations');
    const [searchQuery, setSearchQuery] = useState('');
    const [searchResults, setSearchResults] = useState<ThreadSummary[] | null>(null);
    const [searching, setSearching] = useState(false);
    const [floatingDrag, setFloatingDrag] = useState<FloatingDrag | null>(null);
    const [bouncingTarget, setBouncingTarget] = useState<DropTargetKind | null>(null);
    const [mobileRailOpen, setMobileRailOpen] = useState(false);
    const [activeThread, setActiveThread] = useState<ThreadDetail | null>(initialActive);

    const trashTargetsRef = useRef<Set<HTMLButtonElement>>(new Set());
    const archiveTargetsRef = useRef<Set<HTMLButtonElement>>(new Set());
    const suppressClickRef = useRef(false);
    const dragCleanupRef = useRef<(() => void) | null>(null);
    const bounceTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

    const draggingThreadId = floatingDrag?.thread.id ?? null;
    const draggingCanArchive = Boolean(floatingDrag && !floatingDrag.thread.archived_at);
    const trashDropActive = Boolean(
        floatingDrag && floatingDrag.settling === 'none' && floatingDrag.overTarget === 'trash',
    );
    const archiveDropActive = Boolean(
        floatingDrag && floatingDrag.settling === 'none' && floatingDrag.overTarget === 'archive',
    );
    const trimmedSearch = searchQuery.trim();

    useEffect(
        () => () => {
            dragCleanupRef.current?.();
            if (bounceTimerRef.current !== null) {
                clearTimeout(bounceTimerRef.current);
            }
        },
        [],
    );

    // Search conversations by title and message content (`GET /api/v1/assistant/threads?q=...`).
    useEffect(() => {
        if (!trimmedSearch) {
            setSearchResults(null);
            setSearching(false);
            return;
        }

        const controller = new AbortController();
        setSearching(true);
        const timer = window.setTimeout(() => {
            void fetch(`/api/v1/assistant/threads?q=${encodeURIComponent(trimmedSearch)}`, {
                headers: assistantFetchHeaders(),
                signal: controller.signal,
            })
                .then(async (res) => {
                    if (!res.ok) return;
                    const payload = (await res.json()) as { threads: ThreadSummary[] };
                    setSearchResults(payload.threads);
                })
                .catch(() => {
                    // Ignore aborted search fetches.
                })
                .finally(() => {
                    if (!controller.signal.aborted) {
                        setSearching(false);
                    }
                });
        }, 200);

        return () => {
            window.clearTimeout(timer);
            controller.abort();
        };
    }, [trimmedSearch]);
    const [temporaryMode, setTemporaryMode] = useState(false);
    const [temporaryTurns, setTemporaryTurns] = useState<TurnView[]>([]);

    const [draft, setDraft] = useState('');
    const [streaming, setStreaming] = useState(false);
    const [streamingText, setStreamingText] = useState('');
    const [streamingSteps, setStreamingSteps] = useState<ToolActivityStep[]>([]);
    const [errorMessage, setErrorMessage] = useState<string | null>(null);
    const [lastFailedPrompt, setLastFailedPrompt] = useState<string | null>(null);

    const [renamingId, setRenamingId] = useState<string | null>(null);
    const [renameValue, setRenameValue] = useState('');

    const [panelLoading, setPanelLoading] = useState(false);
    const [busyProposalIds, setBusyProposalIds] = useState<Set<string>>(() => new Set());
    const [busyApplyAllTurnId, setBusyApplyAllTurnId] = useState<string | null>(null);

    const replyRef = useRef<Reply | null>(null);
    const scrollRef = useRef<HTMLDivElement | null>(null);
    const composerRef = useRef<HTMLTextAreaElement | null>(null);
    const savedScrollTopRef = useRef<number>(0);
    const panelTriggerRef = useRef<HTMLElement | null>(null);
    const panelDirtyRef = useRef(false);
    const prevDetailRef = useRef<{ id: string | null; sig: string | null }>({ id: null, sig: null });

    const searchParams = new URL(page.url, 'http://assistant.invalid').searchParams;
    const urlPanelType = searchParams.get('panel_type');
    const urlPanelId = searchParams.get('panel');
    const panelOpen = Boolean(urlPanelType && urlPanelId);
    const panelKey = panelOpen ? `${urlPanelType}:${urlPanelId}` : null;

    const view = useMemo<ReplyView>(
        () => ({
            progress: (reply) => {
                setStreaming(true);
                setStreamingText(reply.text);
                setStreamingSteps(reply.steps);
            },
            turns: (threadId, change) => {
                if (!threadId) {
                    setTemporaryTurns(change);
                    return;
                }
                setActiveThread((prev) =>
                    prev && prev.id === threadId ? { ...prev, turns: change(prev.turns) } : prev,
                );
            },
            fail: ({ prompt, reason }) => {
                setLastFailedPrompt(prompt);
                setErrorMessage(reason);
            },
            end: () => {
                replyRef.current = null;
                setStreaming(false);
                setStreamingText('');
                setStreamingSteps([]);
            },
        }),
        [],
    );

    // The reply still running belongs to the chat being left, so nothing it says may land in the next one.
    const detachReply = useCallback(() => {
        if (replyRef.current) replyRef.current.view = null;
        view.end();
    }, [view]);

    const dropReply = useCallback(() => {
        replyRef.current?.controller.abort();
        detachReply();
    }, [detachReply]);

    const resumeReply = useCallback(
        (threadId: string | undefined) => {
            const reply = threadId ? replies.get(threadId) : undefined;
            if (!reply) return;
            const { turn, failed } = reply;
            if (!turn && !failed) {
                reply.view = view;
                replyRef.current = reply;
                view.progress(reply);
                return;
            }

            replies.delete(reply.threadId ?? '');
            if (failed) view.fail(failed);
            if (turn) {
                view.turns(reply.threadId, (turns) => withAnswer(turns, turn));
            }
        },
        [view],
    );

    useEffect(
        () => () => {
            const reply = replyRef.current;
            if (!reply) return;
            reply.view = null;
            // A private reply has nowhere to come back to.
            if (!reply.threadId) reply.controller.abort();
        },
        [],
    );

    // Back and Forward show the page as it was first read, before any answer or change made on it since.
    useEffect(
        () =>
            router.on('navigate', ({ detail: { type } }) => {
                if (type === 'history') readChats();
            }),
        [],
    );

    const [reads, setReads] = useState(0);
    useEffect(() => {
        const show = () => setReads((count) => count + 1);
        showChats = show;
        return () => {
            if (showChats === show) showChats = undefined;
        };
    }, []);

    // The chat as the server last sent it: on opening, after Back or Undo, and when a record edited beside it is closed.
    useEffect(() => {
        setActiveThread(initialActive);
        resumeReply(initialActive?.id);
    }, [initialActive, reads, resumeReply]);

    useEffect(() => setThreads(initialThreads), [initialThreads, reads]);
    useEffect(() => setArchivedThreads(initialArchived), [initialArchived, reads]);
    useEffect(() => setTrashedThreads(initialTrashed), [initialTrashed, reads]);

    // Detect in-place edits inside the native record slide-over so closing refreshes visual chat cards.
    useEffect(() => {
        const currentId = detail && typeof detail.id === 'string' ? detail.id : null;
        const currentSig = detail ? JSON.stringify(detail) : null;
        if (currentId && prevDetailRef.current.id === currentId && prevDetailRef.current.sig !== currentSig) {
            panelDirtyRef.current = true;
        }
        prevDetailRef.current = { id: currentId, sig: currentSig };
    }, [detail]);

    const leaveConversation = useCallback(() => {
        // ASST-B04: a saved chat's answer goes on being written; a private one has nowhere to come back to.
        if (replyRef.current?.threadId) detachReply();
        else dropReply();
        setErrorMessage(null);
        setLastFailedPrompt(null);
        setDraft('');
        setTemporaryTurns([]);
        replaceBrowserUrl('/assistant');
    }, [detachReply, dropReply]);

    const handleStartTemporaryChat = useCallback(() => {
        leaveConversation();
        setMobileRailOpen(false);
        setTemporaryMode(true);
        setActiveThread(null);
    }, [leaveConversation]);

    const handleExitTemporaryChat = useCallback(() => {
        leaveConversation();
        setTemporaryMode(false);
    }, [leaveConversation]);

    // ASST-B09: the thread is stored with its first message (`ensureThread`), so an unused one leaves no row.
    const handleNewConversation = useCallback(() => {
        leaveConversation();
        setTemporaryMode(false);
        setMobileRailOpen(false);
        setActiveThread(null);
        requestAnimationFrame(() => composerRef.current?.focus());
    }, [leaveConversation]);

    const ensureThread = useCallback(
        async (signal: AbortSignal): Promise<ThreadDetail | null> => {
            if (activeThread) return activeThread;
            const res = await fetch('/api/v1/assistant/threads', {
                method: 'POST',
                headers: assistantFetchHeaders(),
                body: JSON.stringify({}),
                signal,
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
        },
        [activeThread, t],
    );

    const sendPrompt = useCallback(
        async (message: string) => {
            // Set before anything is awaited, so a second Enter finds it and sends nothing.
            if (replyRef.current) return;
            const controller = new AbortController();
            const reply: Reply = { controller, threadId: null, text: '', steps: [], view };
            replyRef.current = reply;

            const fail = (reason: string) => {
                reply.failed = { prompt: message, reason };
                reply.view?.fail(reply.failed);
            };
            const updateTurns = (change: (turns: TurnView[]) => TurnView[]) =>
                reply.view?.turns(reply.threadId, change);

            setErrorMessage(null);
            setLastFailedPrompt(null);
            view.progress(reply);

            const localTurn = (role: 'user' | 'assistant', turn: Partial<TurnView>): TurnView => ({
                id: `local-${role}-${Date.now()}`,
                role,
                content: '',
                status: 'completed',
                tool_activity: [],
                citations: [],
                created_at: new Date().toISOString(),
                ...turn,
            });

            try {
                const target = temporaryMode ? null : await ensureThread(controller.signal);
                if (!temporaryMode && !target) return;

                if (target) {
                    reply.threadId = target.id;
                    replies.set(target.id, reply);
                }

                const sent = localTurn('user', { content: message });
                setDraft('');
                updateTurns((turns) => [...beforeAsking(turns, message), sent]);

                const callbacks: StreamCallbacks = {
                    onTurnStart: ({ user_turn, thread_title }) => {
                        updateTurns((turns) => turns.map((turn) => (turn.id === sent.id ? user_turn : turn)));
                        if (!target) return;
                        setActiveThread((prev) =>
                            prev && prev.id === target.id ? { ...prev, title: thread_title || prev.title } : prev,
                        );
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
                        reply.text += delta;
                        reply.view?.progress(reply);
                    },
                    onToolActivity: (steps) => {
                        reply.steps = steps;
                        reply.view?.progress(reply);
                    },
                    onDone: (turn) => {
                        reply.turn = turn;
                        updateTurns((turns) => withAnswer(turns, turn));
                    },
                    onError: ({ message: serverMessage, code }) => {
                        if (serverMessage) {
                            fail(serverMessage);
                        } else if (code === 'assistant_budget_reached') {
                            fail(t('budgetReached'));
                        } else if (code === 'assistant_disabled') {
                            fail(t('featureDisabled'));
                        } else {
                            fail(t('networkError'));
                        }
                    },
                };

                if (target) {
                    await streamAssistantMessage(target.id, message, callbacks, controller.signal);
                } else {
                    const history: TemporaryHistoryItem[] = beforeAsking(temporaryTurns, message)
                        .filter(
                            (turn): turn is TurnView & { role: 'user' | 'assistant' } =>
                                (turn.role === 'user' || turn.role === 'assistant') && turn.content.trim().length > 0,
                        )
                        .map((turn) => ({ role: turn.role, content: cutText(turn.content.trim(), MAX_HISTORY_CHARS) }));
                    await streamTemporaryAssistantMessage(message, history, callbacks, controller.signal);
                }

                if (!reply.turn && !reply.failed) fail(t('networkError'));
            } catch (err) {
                if ((err as Error).name !== 'AbortError') {
                    fail(t('networkError'));
                } else if (reply.text.trim() || reply.steps.length > 0) {
                    // ASST-B04: keep what was said before the reader stopped it.
                    const stopped = localTurn('assistant', {
                        content: reply.text,
                        status: 'stopped',
                        tool_activity: reply.steps,
                    });
                    updateTurns((turns) => [...turns, stopped]);
                }
            } finally {
                // Kept only when it ended out of sight, for the reader's return.
                if (reply.threadId && (reply.view || !(reply.turn || reply.failed))) replies.delete(reply.threadId);
                reply.view?.end();
            }
        },
        [ensureThread, t, temporaryMode, temporaryTurns, view],
    );

    const handleStop = useCallback(() => {
        replyRef.current?.controller.abort();
    }, []);

    const handleRetry = useCallback(() => {
        if (!lastFailedPrompt) return;
        const prompt = lastFailedPrompt;
        setLastFailedPrompt(null);
        void sendPrompt(prompt);
    }, [lastFailedPrompt, sendPrompt]);

    /** Changes a chat. Says why and returns nothing when it could not. */
    const changeThread = useCallback(
        async <T,>(path: string, method: string, body?: object): Promise<T | null> => {
            try {
                const res = await fetch(`/api/v1/assistant/threads/${path}`, {
                    method,
                    headers: assistantFetchHeaders(),
                    body: body && JSON.stringify(body),
                });
                const payload = (await res.json().catch(() => ({}))) as T & { message?: string };
                if (res.ok) return payload;
                notice(payload.message ?? t('proposalRequestFailed'));
            } catch {
                notice(t('proposalRequestFailed'));
            }
            return null;
        },
        [notice, t],
    );

    const handleDismissContext = useCallback(async () => {
        if (!activeThread) return;
        if (!(await changeThread(activeThread.id, 'PATCH', { clear_context: true }))) return;
        setActiveThread((prev) => (prev ? { ...prev, context: null } : prev));
        setThreads((prev) => prev.map((item) => (item.id === activeThread.id ? { ...item, context: null } : item)));
    }, [activeThread, changeThread]);

    const handleSaveRename = useCallback(
        async (threadId: string) => {
            const trimmed = renameValue.trim();
            if (!trimmed) {
                setRenamingId(null);
                return;
            }
            // Left open on failure, so the new title is not lost.
            if (!(await changeThread(threadId, 'PATCH', { title: trimmed }))) return;
            const retitle = (item: ThreadSummary) => (item.id === threadId ? { ...item, title: trimmed } : item);
            setThreads((prev) => prev.map(retitle));
            setArchivedThreads((prev) => prev.map(retitle));
            setActiveThread((prev) => (prev && prev.id === threadId ? { ...prev, title: trimmed } : prev));
            setRenamingId(null);
        },
        [changeThread, renameValue],
    );

    const handleToggleArchive = useCallback(
        async (thread: ThreadSummary, archive: boolean) => {
            const applyArchiveState = (target: ThreadSummary, archivedAt: string | null) => {
                const updated: ThreadSummary = { ...target, archived_at: archivedAt };
                if (archivedAt) {
                    setThreads((prev) => prev.filter((item) => item.id !== target.id));
                    setArchivedThreads((prev) => [updated, ...prev.filter((item) => item.id !== target.id)]);
                } else {
                    setArchivedThreads((prev) => prev.filter((item) => item.id !== target.id));
                    setThreads((prev) => [updated, ...prev.filter((item) => item.id !== target.id)]);
                }
                setActiveThread((prev) =>
                    prev && prev.id === target.id ? { ...prev, archived_at: archivedAt } : prev,
                );
            };

            const payload = await changeThread<{ archived_at: string | null }>(
                `${thread.id}/archive`,
                archive ? 'POST' : 'DELETE',
            );
            if (!payload) return;
            applyArchiveState(thread, payload.archived_at);

            undoToast({
                message: archive ? t('archivedToast') : t('unarchivedToast'),
                labels: { undo: c('undo'), failed: t('undoFailed') },
                undo: async () => {
                    const undoRes = await fetch(`/api/v1/assistant/threads/${thread.id}/archive`, {
                        method: archive ? 'DELETE' : 'POST',
                        headers: assistantFetchHeaders(),
                    });
                    if (!undoRes.ok) throw new Error('undo_failed');
                    readChats();
                },
            });
        },
        [c, changeThread, t, undoToast],
    );

    const handleRestoreThread = useCallback(
        async (thread: ThreadSummary) => {
            const payload = await changeThread<{ thread: ThreadSummary }>(`${thread.id}/restore`, 'POST');
            if (!payload) return;
            const restored = payload.thread;
            setTrashedThreads((prev) => prev.filter((item) => item.id !== restored.id));
            if (restored.archived_at) {
                setArchivedThreads((prev) => [restored, ...prev.filter((item) => item.id !== restored.id)]);
            } else {
                setThreads((prev) => [restored, ...prev.filter((item) => item.id !== restored.id)]);
            }
            setActiveThread((prev) => (prev && prev.id === restored.id ? { ...prev, deleted_at: null } : prev));
        },
        [changeThread],
    );

    const handleTrashThread = useCallback(
        async (thread: ThreadSummary) => {
            const wasActiveDetail = activeThread && activeThread.id === thread.id ? activeThread : null;
            const payload = await changeThread<{ deleted_at: string | null }>(thread.id, 'DELETE');
            if (!payload) return;
            const trashed: ThreadSummary = { ...thread, deleted_at: payload.deleted_at ?? new Date().toISOString() };

            setThreads((prev) => prev.filter((item) => item.id !== thread.id));
            setArchivedThreads((prev) => prev.filter((item) => item.id !== thread.id));
            setTrashedThreads((prev) => [trashed, ...prev.filter((item) => item.id !== thread.id)]);

            if (wasActiveDetail) {
                dropReply();
                setActiveThread(null);
                replaceBrowserUrl('/assistant');
            }

            undoToast({
                message: t('trashedToast'),
                labels: { undo: c('undo'), failed: t('undoFailed') },
                undo: async () => {
                    const undoRes = await fetch(`/api/v1/assistant/threads/${thread.id}/restore`, {
                        method: 'POST',
                        headers: assistantFetchHeaders(),
                    });
                    if (!undoRes.ok) throw new Error('undo_failed');
                    // Opened again only when no other chat was opened since.
                    if (wasActiveDetail && window.location.pathname === '/assistant') {
                        replaceBrowserUrl(`/assistant/${thread.id}`);
                    }
                    readChats();
                },
            });
        },
        [activeThread, c, changeThread, dropReply, t, undoToast],
    );

    const handleForceDeleteThread = useCallback(
        async (thread: ThreadSummary) => {
            if (!(await changeThread(`${thread.id}/trash`, 'DELETE'))) return;
            setTrashedThreads((prev) => prev.filter((item) => item.id !== thread.id));
            if (activeThread?.id === thread.id) {
                setActiveThread(null);
                replaceBrowserUrl('/assistant');
            }
        },
        [activeThread, changeThread],
    );

    const registerTrashTarget = useCallback((el: HTMLButtonElement | null) => {
        if (!el) return;
        trashTargetsRef.current.add(el);
        return () => {
            trashTargetsRef.current.delete(el);
        };
    }, []);

    const registerArchiveTarget = useCallback((el: HTMLButtonElement | null) => {
        if (!el) return;
        archiveTargetsRef.current.add(el);
        return () => {
            archiveTargetsRef.current.delete(el);
        };
    }, []);

    const findHoveredDropTarget = useCallback(
        (clientX: number, clientY: number, allowArchive: boolean): { kind: DropTargetKind; rect: DOMRect } | null => {
            const checkSet = (set: Set<HTMLButtonElement>, kind: DropTargetKind) => {
                for (const el of set) {
                    const rect = el.getBoundingClientRect();
                    if (rect.width === 0 || rect.height === 0) continue;
                    if (
                        clientX >= rect.left - DROP_MAGNET_PX &&
                        clientX <= rect.right + DROP_MAGNET_PX &&
                        clientY >= rect.top - DROP_MAGNET_PX &&
                        clientY <= rect.bottom + DROP_MAGNET_PX
                    ) {
                        return { kind, rect };
                    }
                }
                return null;
            };

            return (
                checkSet(trashTargetsRef.current, 'trash') ??
                (allowArchive ? checkSet(archiveTargetsRef.current, 'archive') : null)
            );
        },
        [],
    );

    const handleThreadPointerDown = useCallback(
        (thread: ThreadSummary, event: ReactPointerEvent<HTMLLIElement>) => {
            if (event.button !== 0 || renamingId === thread.id) return;
            // The options menu is drawn outside the row, but React still bubbles its presses to here.
            const pressed = event.target as HTMLElement;
            if (!event.currentTarget.contains(pressed) || pressed.closest('button')) return;

            const rowEl = event.currentTarget;
            const rect = rowEl.getBoundingClientRect();
            const startX = event.clientX;
            const startY = event.clientY;
            const offsetX = startX - rect.left;
            const offsetY = startY - rect.top;
            const allowArchive = !thread.archived_at;

            let started = false;
            let settleTimer: ReturnType<typeof setTimeout> | null = null;

            const restoreBodyStyles = () => {
                document.body.style.cursor = '';
                document.body.style.userSelect = '';
            };

            const detach = () => {
                window.removeEventListener('pointermove', onMove);
                window.removeEventListener('pointerup', onEnd);
                window.removeEventListener('pointercancel', onEnd);
                restoreBodyStyles();
            };

            const onMove = (moved: PointerEvent) => {
                if (!started) {
                    if (Math.hypot(moved.clientX - startX, moved.clientY - startY) < DRAG_ACTIVATION_PX) {
                        return;
                    }
                    started = true;
                    suppressClickRef.current = true;
                    document.body.style.cursor = 'grabbing';
                    document.body.style.userSelect = 'none';
                }

                const hit = findHoveredDropTarget(moved.clientX, moved.clientY, allowArchive);
                setFloatingDrag({
                    thread,
                    originX: rect.left,
                    originY: rect.top,
                    width: rect.width,
                    height: rect.height,
                    x: moved.clientX - offsetX,
                    y: moved.clientY - offsetY,
                    grab: { x: offsetX, y: offsetY },
                    overTarget: hit?.kind ?? null,
                    settling: 'none',
                });
            };

            const onEnd = (ended: PointerEvent) => {
                detach();
                if (!started) {
                    dragCleanupRef.current = null;
                    return;
                }

                // Clear the click suppressor after the browser dispatches any trailing click event.
                window.setTimeout(() => {
                    suppressClickRef.current = false;
                }, 0);

                const hit =
                    ended.type === 'pointerup'
                        ? findHoveredDropTarget(ended.clientX, ended.clientY, allowArchive)
                        : null;

                if (hit) {
                    setFloatingDrag({
                        thread,
                        originX: rect.left,
                        originY: rect.top,
                        width: rect.width,
                        height: rect.height,
                        x: hit.rect.left + (hit.rect.width - rect.width) / 2,
                        y: hit.rect.top + (hit.rect.height - rect.height) / 2,
                        overTarget: hit.kind,
                        settling: hit.kind,
                    });
                    settleTimer = setTimeout(
                        () => {
                            settleTimer = null;
                            dragCleanupRef.current = null;
                            setFloatingDrag(null);
                            setBouncingTarget(hit.kind);
                            if (bounceTimerRef.current !== null) clearTimeout(bounceTimerRef.current);
                            bounceTimerRef.current = setTimeout(() => setBouncingTarget(null), 260);
                            if (hit.kind === 'trash') {
                                void handleTrashThread(thread);
                            } else {
                                void handleToggleArchive(thread, true);
                            }
                        },
                        still() ? 0 : 190,
                    );
                } else {
                    setFloatingDrag({
                        thread,
                        originX: rect.left,
                        originY: rect.top,
                        width: rect.width,
                        height: rect.height,
                        x: rect.left,
                        y: rect.top,
                        overTarget: null,
                        settling: 'return',
                    });
                    settleTimer = setTimeout(
                        () => {
                            settleTimer = null;
                            dragCleanupRef.current = null;
                            setFloatingDrag(null);
                        },
                        still() ? 0 : 210,
                    );
                }
            };

            dragCleanupRef.current?.();
            dragCleanupRef.current = () => {
                detach();
                if (settleTimer !== null) {
                    clearTimeout(settleTimer);
                    settleTimer = null;
                }
                dragCleanupRef.current = null;
            };

            window.addEventListener('pointermove', onMove);
            window.addEventListener('pointerup', onEnd);
            window.addEventListener('pointercancel', onEnd);
        },
        [findHoveredDropTarget, handleToggleArchive, handleTrashThread, renamingId],
    );

    const replaceProposalsInActiveThread = useCallback((updatedList: AssistantProposalView[]) => {
        if (updatedList.length === 0) return;
        const byId = new Map(updatedList.map((item) => [item.id, item]));
        setActiveThread((prev) => {
            if (!prev) return prev;
            return {
                ...prev,
                turns: prev.turns.map((turn) =>
                    turn.proposals && turn.proposals.some((p) => byId.has(p.id))
                        ? { ...turn, proposals: turn.proposals.map((p) => byId.get(p.id) ?? p) }
                        : turn,
                ),
            };
        });
    }, []);

    const handleApplyProposal = useCallback(
        async (proposal: AssistantProposalView, edits?: Record<string, unknown>) => {
            setBusyProposalIds((prev) => new Set(prev).add(proposal.id));
            try {
                const res = await fetch(`/api/v1/assistant/proposals/${proposal.id}/apply`, {
                    method: 'POST',
                    headers: assistantFetchHeaders(),
                    body: JSON.stringify({ edits: edits ?? null }),
                });
                const payload = (await res.json().catch(() => ({}))) as {
                    proposal?: AssistantProposalView;
                    message?: string;
                };
                if (payload.proposal) {
                    replaceProposalsInActiveThread([payload.proposal]);
                }
                if (!res.ok) {
                    if (payload.message) notice(payload.message);
                    return;
                }

                const applied = payload.proposal;
                if (applied) {
                    undoToast({
                        message: t('proposalAppliedToast'),
                        completion: true,
                        labels: { undo: c('undo'), failed: t('proposalUndoConflict') },
                        undo: async () => {
                            const undoRes = await fetch(`/api/v1/assistant/proposals/${applied.id}/undo`, {
                                method: 'POST',
                                headers: assistantFetchHeaders(),
                            });
                            if (!undoRes.ok) throw new Error('undo_failed');
                            readChats();
                        },
                    });
                }
            } catch {
                notice(t('proposalRequestFailed'));
            } finally {
                setBusyProposalIds((prev) => {
                    const next = new Set(prev);
                    next.delete(proposal.id);
                    return next;
                });
            }
        },
        [c, notice, replaceProposalsInActiveThread, t, undoToast],
    );

    const handleDiscardProposal = useCallback(
        async (proposal: AssistantProposalView) => {
            setBusyProposalIds((prev) => new Set(prev).add(proposal.id));
            try {
                const res = await fetch(`/api/v1/assistant/proposals/${proposal.id}/discard`, {
                    method: 'POST',
                    headers: assistantFetchHeaders(),
                });
                const payload = (await res.json().catch(() => ({}))) as {
                    proposal?: AssistantProposalView;
                    message?: string;
                };
                if (payload.proposal) {
                    replaceProposalsInActiveThread([payload.proposal]);
                }
                if (!res.ok && payload.message) notice(payload.message);
            } catch {
                notice(t('proposalRequestFailed'));
            } finally {
                setBusyProposalIds((prev) => {
                    const next = new Set(prev);
                    next.delete(proposal.id);
                    return next;
                });
            }
        },
        [notice, replaceProposalsInActiveThread, t],
    );

    const handleApplyAllProposals = useCallback(
        async (turnId: string, editsById: Record<string, Record<string, unknown>>) => {
            setBusyApplyAllTurnId(turnId);
            // The server answers with the whole group. Undo takes back only what this press applied.
            const waiting = new Set(
                activeThread?.turns
                    .flatMap((turn) => turn.proposals ?? [])
                    .filter((p) => p.status === 'pending')
                    .map((p) => p.id),
            );
            try {
                const res = await fetch(`/api/v1/assistant/turns/${turnId}/proposals/apply-all`, {
                    method: 'POST',
                    headers: assistantFetchHeaders(),
                    body: JSON.stringify({ edits_by_id: editsById }),
                });
                const payload = (await res.json().catch(() => ({}))) as {
                    proposals?: AssistantProposalView[];
                    message?: string;
                };
                if (!res.ok) {
                    if (payload.message) notice(payload.message);
                    return;
                }
                const updated = payload.proposals ?? [];
                replaceProposalsInActiveThread(updated);

                const newlyApplied = updated.filter((p) => p.status === 'applied' && waiting.has(p.id));
                if (newlyApplied.length > 0) {
                    undoToast({
                        message: t('proposalAppliedToast'),
                        completion: true,
                        labels: { undo: c('undo'), failed: t('proposalUndoConflict') },
                        undo: async () => {
                            let hadError = false;
                            for (const item of [...newlyApplied].reverse()) {
                                const undoRes = await fetch(`/api/v1/assistant/proposals/${item.id}/undo`, {
                                    method: 'POST',
                                    headers: assistantFetchHeaders(),
                                });
                                if (!undoRes.ok) hadError = true;
                            }
                            readChats();
                            if (hadError) throw new Error('undo_failed');
                        },
                    });
                }
            } catch {
                notice(t('proposalRequestFailed'));
            } finally {
                setBusyApplyAllTurnId(null);
            }
        },
        [activeThread, c, notice, replaceProposalsInActiveThread, t, undoToast],
    );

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

        const shouldRefreshThread = panelDirtyRef.current && !temporaryMode;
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
    }, [temporaryMode]);

    const rowClass = (selected: boolean) =>
        cn(
            'group flex min-h-10 items-center gap-1 rounded-xl border border-transparent ps-3 pe-1 text-sm text-text transition-colors duration-150 hover:bg-[var(--nav-hover)] pointer-coarse:min-h-11 rtl:text-[15px]',
            selected && 'bg-[var(--nav-selected)] font-medium hover:bg-[var(--nav-selected)]',
        );

    const renderThreadLink = (
        thread: ThreadSummary,
        selected: boolean,
        onClick?: (event: ReactMouseEvent<Element>) => void,
    ) => (
        <Link
            href={`/assistant/${thread.id}`}
            draggable={false}
            aria-current={selected ? 'page' : undefined}
            title={thread.title || undefined}
            onClick={onClick}
            className="flex min-w-0 flex-1 flex-col justify-center self-stretch rounded-lg py-2 text-start outline-none focus-visible:ring-2 focus-visible:ring-accent"
        >
            <span className="flex items-center gap-1.5">
                <bdi className="min-w-0 truncate">{thread.title || t('untitledThread')}</bdi>
                {trimmedSearch && thread.archived_at && (
                    <Archive className="size-3.5 shrink-0 text-text-faint" aria-label={t('archivedBadge')} />
                )}
            </span>
            {thread.snippet && (
                <bdi className="mt-0.5 block truncate text-xs font-normal text-text-muted">{thread.snippet}</bdi>
            )}
        </Link>
    );

    // Every action on a conversation, by press or keyboard; dragging to the foot is the shortcut (WCAG 2.5.7).
    const renderRowMenu = (thread: ThreadSummary, items: ReactNode) => (
        <Menu>
            <MenuTrigger
                aria-label={t('conversationOptions', { title: thread.title || t('untitledThread') })}
                className="grid size-8 shrink-0 cursor-pointer place-items-center rounded-lg text-text-muted opacity-0 transition-opacity outline-none group-focus-within:opacity-100 group-hover:opacity-100 hover:bg-text/10 hover:text-text focus-visible:ring-2 focus-visible:ring-accent aria-expanded:bg-text/10 aria-expanded:opacity-100 pointer-coarse:size-11 pointer-coarse:opacity-100"
            >
                <Ellipsis className="size-4" aria-hidden={true} />
            </MenuTrigger>
            <MenuContent>{items}</MenuContent>
        </Menu>
    );

    const renderThreadRow = (thread: ThreadSummary, onSelect?: () => void) => {
        const selected = !temporaryMode && activeThread?.id === thread.id;
        const isRenaming = renamingId === thread.id;

        if (isRenaming) {
            return (
                <li key={thread.id} className="flex items-center gap-1 rounded-xl bg-[var(--nav-hover)] px-1 py-1">
                    <Input
                        value={renameValue}
                        autoFocus={true}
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

        const isBeingDragged = draggingThreadId === thread.id;

        return (
            <li
                key={thread.id}
                draggable={false}
                onPointerDown={(event) => handleThreadPointerDown(thread, event)}
                className={cn(
                    rowClass(selected && !isBeingDragged),
                    'select-none',
                    isBeingDragged && 'border-dashed border-border/60 bg-text/[0.025] opacity-35',
                )}
            >
                {renderThreadLink(thread, selected, (event) => {
                    if (suppressClickRef.current) {
                        event.preventDefault();
                        return;
                    }
                    onSelect?.();
                })}
                {renderRowMenu(
                    thread,
                    <>
                        <MenuItem
                            onClick={() => {
                                setRenamingId(thread.id);
                                setRenameValue(thread.title);
                            }}
                        >
                            <Pencil aria-hidden={true} />
                            {t('rename')}
                        </MenuItem>
                        <MenuItem onClick={() => void handleToggleArchive(thread, !thread.archived_at)}>
                            {thread.archived_at ? (
                                <ArchiveRestore aria-hidden={true} />
                            ) : (
                                <Archive aria-hidden={true} />
                            )}
                            {thread.archived_at ? t('unarchive') : t('archive')}
                        </MenuItem>
                        <MenuItem tone="danger" onClick={() => void handleTrashThread(thread)}>
                            <Trash2 aria-hidden={true} />
                            {t('moveToTrash')}
                        </MenuItem>
                    </>,
                )}
            </li>
        );
    };

    const renderTrashedRow = (thread: ThreadSummary, onSelect?: () => void) => {
        const selected = !temporaryMode && activeThread?.id === thread.id;

        return (
            <li key={thread.id} className={rowClass(selected)}>
                {renderThreadLink(thread, selected, onSelect)}
                {renderRowMenu(
                    thread,
                    <>
                        <MenuItem onClick={() => void handleRestoreThread(thread)}>
                            <RotateCcw aria-hidden={true} />
                            {t('restore')}
                        </MenuItem>
                        <MenuItem tone="danger" onClick={() => void handleForceDeleteThread(thread)}>
                            <Trash2 aria-hidden={true} />
                            {t('deleteForever')}
                        </MenuItem>
                    </>,
                )}
            </li>
        );
    };

    const renderListView = (
        title: string,
        list: ThreadSummary[],
        empty: string,
        row: (t: ThreadSummary) => ReactNode,
    ) => (
        <>
            <button
                type="button"
                onClick={() => setRailView('conversations')}
                className="mb-1 flex min-h-9 w-full cursor-pointer items-center gap-2 rounded-lg px-3 text-sm font-medium text-text transition-colors outline-none hover:bg-[var(--nav-hover)] focus-visible:ring-2 focus-visible:ring-accent pointer-coarse:min-h-11"
            >
                <ArrowLeft className="size-4 text-text-muted rtl:rotate-180" aria-hidden={true} />
                <span className="sr-only">{c('backTo', { name: t('conversations') })}</span>
                {title}
            </button>
            {list.length === 0 ? (
                <p className="px-3 py-4 text-sm text-text-muted">{empty}</p>
            ) : (
                <ul className="grid grid-cols-1 gap-0.5">{list.map(row)}</ul>
            )}
        </>
    );

    // Archive and Trash: quiet doors at rest, two large targets while a conversation is dragged.
    const renderDropDoor = (kind: DropTargetKind) => {
        const trash = kind === 'trash';
        const Icon = trash ? Trash2 : Archive;
        const view = trash ? 'trash' : 'archived';
        const total = (trash ? trashedThreads : archivedThreads).length;
        const open = !trimmedSearch && railView === view;
        const armed = trash ? draggingThreadId !== null : draggingCanArchive;
        const over = trash ? trashDropActive : archiveDropActive;
        const landed = bouncingTarget === kind;
        const label = t(trash ? 'trash' : 'archivedConversations');

        return (
            <button
                ref={trash ? registerTrashTarget : registerArchiveTarget}
                type="button"
                aria-pressed={open}
                onClick={() => {
                    setSearchQuery('');
                    setRailView(open ? 'conversations' : view);
                }}
                className={cn(
                    'flex min-w-0 flex-1 cursor-pointer items-center justify-center gap-1.5 rounded-xl border border-transparent px-1.5 text-xs text-text-muted transition-colors duration-200 ease-out outline-none hover:bg-[var(--nav-hover)] hover:text-text focus-visible:ring-2 focus-visible:ring-accent',
                    draggingThreadId ? 'h-16 flex-col' : 'h-9 pointer-coarse:h-11',
                    open && !armed && 'bg-[var(--nav-selected)] text-text',
                    armed &&
                        (trash
                            ? 'border-dashed border-danger/45 bg-danger/[0.06] text-danger'
                            : 'border-dashed border-accent/40 bg-accent/[0.06] text-accent'),
                    (over || landed) &&
                        (trash
                            ? 'border-solid border-danger/75 bg-danger/15 text-danger'
                            : 'border-solid border-accent/70 bg-accent/15 text-accent'),
                )}
            >
                <Icon className="size-4 shrink-0" strokeWidth={1.75} aria-hidden={true} />
                <span className="truncate">{label}</span>
                {!draggingThreadId && total > 0 && (
                    <span className="shrink-0 text-text-faint tabular-nums">{count(total)}</span>
                )}
            </button>
        );
    };

    const renderRailList = (onSelect?: () => void) => (
        <div className="-m-1 flex min-h-0 flex-1 flex-col overflow-hidden p-1">
            <div className="flex shrink-0 items-center gap-2">
                <Button
                    className="create-action min-w-0 flex-1"
                    onClick={() => {
                        setRailView('conversations');
                        setSearchQuery('');
                        handleNewConversation();
                    }}
                >
                    <Plus aria-hidden={true} />
                    <span className="truncate">{t('newConversation')}</span>
                </Button>
                <button
                    type="button"
                    aria-pressed={temporaryMode}
                    aria-label={t('temporaryChat')}
                    title={t('temporaryChat')}
                    onClick={() => {
                        setRailView('conversations');
                        setSearchQuery('');
                        handleStartTemporaryChat();
                    }}
                    className={cn(
                        'grid size-11 shrink-0 cursor-pointer place-items-center rounded-xl text-text-muted transition-colors outline-none hover:bg-[var(--nav-hover)] hover:text-text focus-visible:ring-2 focus-visible:ring-accent',
                        temporaryMode && 'bg-[var(--nav-selected)] text-accent hover:text-accent',
                    )}
                >
                    <EyeOff className="size-[18px]" strokeWidth={1.75} aria-hidden={true} />
                </button>
            </div>

            <div className="relative mt-2 shrink-0">
                <Search
                    className="pointer-events-none absolute start-3 top-1/2 size-4 -translate-y-1/2 text-text-faint"
                    aria-hidden={true}
                />
                <input
                    type="search"
                    value={searchQuery}
                    onChange={(e) => setSearchQuery(e.target.value)}
                    placeholder={t('searchPlaceholder')}
                    aria-label={t('searchPlaceholder')}
                    className="h-10 w-full rounded-xl bg-text/[0.05] ps-9 pe-9 text-sm text-text transition-colors outline-none placeholder:text-text-muted hover:bg-text/[0.07] focus-visible:ring-2 focus-visible:ring-accent pointer-coarse:h-11 pointer-coarse:text-base [&::-webkit-search-cancel-button]:hidden"
                />
                {searchQuery && (
                    <button
                        type="button"
                        aria-label={c('clear')}
                        onClick={() => setSearchQuery('')}
                        className="absolute end-1 top-1/2 grid size-8 -translate-y-1/2 cursor-pointer place-items-center rounded-lg text-text-muted transition-colors hover:bg-text/10 hover:text-text"
                    >
                        <X className="size-4" aria-hidden={true} />
                    </button>
                )}
            </div>

            <div className="mt-3 min-h-0 flex-1 overflow-y-auto">
                {trimmedSearch ? (
                    searching && searchResults === null ? (
                        <p className="px-3 py-4 text-sm text-text-muted">{c('loading')}</p>
                    ) : !searchResults || searchResults.length === 0 ? (
                        <p role="status" className="px-3 py-4 text-sm text-text-muted">
                            {t('searchEmpty')}
                        </p>
                    ) : (
                        <ul aria-label={t('searchResults')} className="grid grid-cols-1 gap-0.5">
                            {searchResults.map((thread) => renderThreadRow(thread, onSelect))}
                        </ul>
                    )
                ) : railView === 'trash' ? (
                    renderListView(t('trash'), trashedThreads, t('emptyTrash'), (thread) =>
                        renderTrashedRow(thread, onSelect),
                    )
                ) : railView === 'archived' ? (
                    renderListView(t('archivedConversations'), archivedThreads, t('emptyArchived'), (thread) =>
                        renderThreadRow(thread, onSelect),
                    )
                ) : threads.length === 0 ? (
                    <p className="px-3 py-4 text-sm text-text-muted">{t('emptyThreads')}</p>
                ) : (
                    groupThreads(threads, new Date()).map((group) => (
                        <section key={group.key} aria-label={t(group.key)} className="mb-4 last:mb-1">
                            <h2 className="px-3 pb-1.5 text-xs text-text-muted">{t(group.key)}</h2>
                            <ul className="grid grid-cols-1 gap-0.5">
                                {group.threads.map((thread) => renderThreadRow(thread, onSelect))}
                            </ul>
                        </section>
                    ))
                )}
            </div>

            <div className="mt-2 flex shrink-0 gap-1 border-t border-border/50 pt-2">
                {renderDropDoor('archive')}
                {renderDropDoor('trash')}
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
                                {temporaryMode ? (
                                    <EyeOff className="size-5 shrink-0 text-accent" strokeWidth={1.75} aria-hidden />
                                ) : (
                                    <MessageSquare
                                        className="size-5 shrink-0 text-accent"
                                        strokeWidth={1.75}
                                        aria-hidden
                                    />
                                )}
                                <span className="truncate">
                                    {temporaryMode ? t('temporaryChat') : activeThread?.title || t('conversations')}
                                </span>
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
                        className="entity-rail my-4 hidden w-64 shrink-0 flex-col overflow-hidden rounded-[20px] border border-border/60 bg-bg/50 p-3 lg:flex"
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
                            turns={temporaryMode ? temporaryTurns : (activeThread?.turns ?? [])}
                            context={temporaryMode ? null : (activeThread?.context ?? null)}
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
                            onDismissContext={
                                !temporaryMode && activeThread?.context ? () => void handleDismissContext() : undefined
                            }
                            onOpenCitation={(citation, trigger) => handleOpenCitation(citation, trigger)}
                            scrollContainerRef={scrollRef}
                            composerRef={composerRef}
                            temporary={temporaryMode}
                            onExitTemporary={handleExitTemporaryChat}
                            threadTitle={!temporaryMode ? activeThread?.title : null}
                            isArchived={Boolean(!temporaryMode && activeThread?.archived_at)}
                            isTrashed={Boolean(!temporaryMode && activeThread?.deleted_at)}
                            onToggleArchive={
                                !temporaryMode && activeThread && !activeThread.deleted_at
                                    ? () => void handleToggleArchive(activeThread, !activeThread.archived_at)
                                    : undefined
                            }
                            onTrash={
                                !temporaryMode && activeThread && !activeThread.deleted_at
                                    ? () => void handleTrashThread(activeThread)
                                    : undefined
                            }
                            onRestore={
                                !temporaryMode && activeThread && activeThread.deleted_at
                                    ? () => void handleRestoreThread(activeThread)
                                    : undefined
                            }
                            onForceDelete={
                                !temporaryMode && activeThread && activeThread.deleted_at
                                    ? () => void handleForceDeleteThread(activeThread)
                                    : undefined
                            }
                            assignees={assignees}
                            today={today}
                            busyProposalIds={busyProposalIds}
                            busyApplyAllTurnId={busyApplyAllTurnId}
                            onApplyProposal={(proposal, edits) => void handleApplyProposal(proposal, edits)}
                            onDiscardProposal={(proposal) => void handleDiscardProposal(proposal)}
                            onApplyAllProposals={(turnId, editsById) => void handleApplyAllProposals(turnId, editsById)}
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

                    {/* Custom elevated floating drag pill — replaces browser's native URL drag ghost */}
                    {floatingDrag &&
                        typeof document !== 'undefined' &&
                        createPortal(
                            <div
                                dir={dir}
                                aria-hidden={true}
                                className="pointer-events-none fixed top-0 left-0 z-[70] will-change-transform"
                                style={{
                                    width: floatingDrag.width,
                                    height: floatingDrag.height,
                                    transform: `translate3d(${floatingDrag.x}px, ${floatingDrag.y}px, 0)`,
                                    transition:
                                        floatingDrag.settling === 'none' || still()
                                            ? 'none'
                                            : `transform ${floatingDrag.settling === 'return' ? 210 : 190}ms ${SPRING_EASE}`,
                                }}
                            >
                                <div
                                    style={
                                        floatingDrag.grab && {
                                            transformOrigin: `${floatingDrag.grab.x}px ${floatingDrag.grab.y}px`,
                                        }
                                    }
                                    className={cn(
                                        'flex h-full w-full items-center gap-2.5 rounded-xl border px-3 text-nav font-medium backdrop-blur-md transition-all duration-150 ease-out',
                                        floatingDrag.settling === 'trash'
                                            ? 'scale-50 border-danger/70 bg-danger/20 text-danger opacity-0 shadow-none'
                                            : floatingDrag.settling === 'archive'
                                              ? 'scale-50 border-accent/70 bg-accent/20 text-accent opacity-0 shadow-none'
                                              : floatingDrag.settling === 'return'
                                                ? 'scale-100 rotate-0 border-border/60 bg-surface/95 text-text shadow-md'
                                                : floatingDrag.overTarget === 'trash'
                                                  ? 'scale-50 rotate-0 border-danger/65 bg-danger/15 text-danger shadow-[0_14px_30px_-10px_rgba(239,68,68,0.35)]'
                                                  : floatingDrag.overTarget === 'archive'
                                                    ? 'scale-50 rotate-0 border-accent/65 bg-accent/15 text-accent shadow-[0_14px_30px_-10px_rgba(59,130,246,0.28)]'
                                                    : cn(
                                                          'scale-[1.03] border-border/80 bg-surface/95 text-text shadow-[0_16px_36px_-10px_rgba(0,0,0,0.45)] ring-1 ring-text/[0.06]',
                                                          dir === 'rtl' ? 'rotate-[1deg]' : '-rotate-[1deg]',
                                                      ),
                                    )}
                                >
                                    {floatingDrag.overTarget === 'trash' ? (
                                        <Trash2 className="size-4 shrink-0 text-danger" strokeWidth={1.75} />
                                    ) : floatingDrag.overTarget === 'archive' ? (
                                        <Archive className="size-4 shrink-0 text-accent" strokeWidth={1.75} />
                                    ) : null}
                                    <span className="min-w-0 flex-1 truncate">
                                        {floatingDrag.thread.title || t('untitledThread')}
                                    </span>
                                </div>
                            </div>,
                            document.body,
                        )}
                </div>
            )}
        </>
    );
}

AssistantIndex.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;
