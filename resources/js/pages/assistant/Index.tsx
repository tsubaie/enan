import { Head, Link, router, usePage } from '@inertiajs/react';
import {
    Archive,
    ArrowLeft,
    Check,
    ChevronDown,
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
    useRef,
    useState,
    type PointerEvent as ReactPointerEvent,
    type ReactNode,
} from 'react';
import { createPortal } from 'react-dom';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { CountCircle } from '@/components/CountCircle';
import { Dialog, DialogContent, DialogTitle } from '@/components/Dialog';
import { Input } from '@/components/Input';
import { useNotice, useUndoToast } from '@/components/Toast';
import { AssistantThreadView } from '@/components/assistant/AssistantThreadView';
import {
    assistantFetchHeaders,
    streamAssistantMessage,
    streamTemporaryAssistantMessage,
    type TemporaryHistoryItem,
} from '@/components/assistant/stream';
import type {
    AssistantProposalView,
    CitationRef,
    ProposalAssigneeOption,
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

import { AssistantRecordPanel, type AssistantPanelContext, type AssistantPanelKind } from './AssistantRecordPanel';

type Props = {
    chat_enabled: boolean;
    voice_enabled: boolean;
    disabled_message: string | null;
    threads: ThreadSummary[];
    archived_threads: ThreadSummary[];
    trashed_threads: ThreadSummary[];
    assignees?: ProposalAssigneeOption[] | undefined;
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
    overTarget: DropTargetKind | null;
    settling: 'none' | 'return' | DropTargetKind;
};

const DRAG_ACTIVATION_PX = 6;
const DROP_MAGNET_PX = 10;
const SPRING_EASE = 'cubic-bezier(0.22, 1, 0.36, 1)';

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
            if (initialActive) {
                setTemporaryMode(false);
                setTemporaryTurns([]);
            }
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

    const handleStartTemporaryChat = useCallback(() => {
        abortRef.current?.abort();
        setStreaming(false);
        setStreamingText('');
        setStreamingSteps([]);
        setErrorMessage(null);
        setLastFailedPrompt(null);
        setDraft('');
        setMobileRailOpen(false);
        setTemporaryTurns([]);
        setTemporaryMode(true);
        setActiveThread(null);
        replaceBrowserUrl('/assistant');
    }, []);

    const handleExitTemporaryChat = useCallback(() => {
        abortRef.current?.abort();
        setStreaming(false);
        setStreamingText('');
        setStreamingSteps([]);
        setErrorMessage(null);
        setLastFailedPrompt(null);
        setDraft('');
        setTemporaryTurns([]);
        setTemporaryMode(false);
        replaceBrowserUrl('/assistant');
    }, []);

    const handleNewConversation = useCallback(async () => {
        abortRef.current?.abort();
        setStreaming(false);
        setStreamingText('');
        setStreamingSteps([]);
        setErrorMessage(null);
        setLastFailedPrompt(null);
        setTemporaryMode(false);
        setTemporaryTurns([]);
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
            if (temporaryMode) {
                const history: TemporaryHistoryItem[] = temporaryTurns
                    .filter(
                        (turn): turn is TurnView & { role: 'user' | 'assistant' } =>
                            (turn.role === 'user' || turn.role === 'assistant') && turn.content.trim().length > 0,
                    )
                    .map((turn) => ({ role: turn.role, content: turn.content }));

                setDraft('');
                setErrorMessage(null);
                setLastFailedPrompt(null);
                setStreaming(true);
                setStreamingText('');
                setStreamingSteps([]);

                const optimisticUserId = `temp-user-${Date.now()}`;
                const optimisticUserTurn: TurnView = {
                    id: optimisticUserId,
                    role: 'user',
                    content: message,
                    status: 'completed',
                    tool_activity: [],
                    citations: [],
                    created_at: new Date().toISOString(),
                };
                setTemporaryTurns((prev) => [...prev, optimisticUserTurn]);

                const controller = new AbortController();
                abortRef.current = controller;
                let bufferedText = '';
                let bufferedSteps: ToolActivityStep[] = [];
                let finishedNormally = false;

                try {
                    await streamTemporaryAssistantMessage(
                        message,
                        history,
                        {
                            onTurnStart: ({ user_turn }) => {
                                setTemporaryTurns((prev) =>
                                    prev.map((turn) => (turn.id === optimisticUserId ? user_turn : turn)),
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
                                setTemporaryTurns((prev) => [...prev, turn]);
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
                        if (bufferedText.trim() || bufferedSteps.length > 0) {
                            const stoppedTurn: TurnView = {
                                id: `temp-stopped-${Date.now()}`,
                                role: 'assistant',
                                content: bufferedText,
                                status: 'stopped',
                                tool_activity: bufferedSteps,
                                citations: [],
                                created_at: new Date().toISOString(),
                            };
                            setTemporaryTurns((prev) => [...prev, stoppedTurn]);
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
                return;
            }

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
        [ensureThread, t, temporaryMode, temporaryTurns],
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

            const res = await fetch(`/api/v1/assistant/threads/${thread.id}/archive`, {
                method: archive ? 'POST' : 'DELETE',
                headers: assistantFetchHeaders(),
            });
            if (!res.ok) return;
            const payload = (await res.json()) as { archived_at: string | null };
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
                    const undoPayload = (await undoRes.json()) as { archived_at: string | null };
                    applyArchiveState(thread, undoPayload.archived_at);
                },
            });
        },
        [c, t, undoToast],
    );

    const handleRestoreThread = useCallback(async (thread: ThreadSummary) => {
        const res = await fetch(`/api/v1/assistant/threads/${thread.id}/restore`, {
            method: 'POST',
            headers: assistantFetchHeaders(),
        });
        if (!res.ok) return;
        const payload = (await res.json()) as { thread: ThreadSummary };
        const restored = payload.thread;
        setTrashedThreads((prev) => prev.filter((item) => item.id !== restored.id));
        if (restored.archived_at) {
            setArchivedThreads((prev) => [restored, ...prev.filter((item) => item.id !== restored.id)]);
        } else {
            setThreads((prev) => [restored, ...prev.filter((item) => item.id !== restored.id)]);
        }
        setActiveThread((prev) => (prev && prev.id === restored.id ? { ...prev, deleted_at: null } : prev));
    }, []);

    const handleTrashThread = useCallback(
        async (thread: ThreadSummary) => {
            const wasActiveDetail = activeThread && activeThread.id === thread.id ? activeThread : null;
            if (wasActiveDetail) {
                abortRef.current?.abort();
                setStreaming(false);
                setStreamingText('');
                setStreamingSteps([]);
            }

            const res = await fetch(`/api/v1/assistant/threads/${thread.id}`, {
                method: 'DELETE',
                headers: assistantFetchHeaders(),
            });
            if (!res.ok) return;
            const payload = (await res.json()) as { deleted_at: string | null };
            const trashed: ThreadSummary = { ...thread, deleted_at: payload.deleted_at ?? new Date().toISOString() };

            setThreads((prev) => prev.filter((item) => item.id !== thread.id));
            setArchivedThreads((prev) => prev.filter((item) => item.id !== thread.id));
            setTrashedThreads((prev) => [trashed, ...prev.filter((item) => item.id !== thread.id)]);

            if (wasActiveDetail) {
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
                    const undoPayload = (await undoRes.json()) as { thread: ThreadSummary };
                    const restored = undoPayload.thread;
                    setTrashedThreads((prev) => prev.filter((item) => item.id !== restored.id));
                    if (restored.archived_at) {
                        setArchivedThreads((prev) => [restored, ...prev.filter((item) => item.id !== restored.id)]);
                    } else {
                        setThreads((prev) => [restored, ...prev.filter((item) => item.id !== restored.id)]);
                    }
                    if (wasActiveDetail) {
                        setActiveThread({ ...wasActiveDetail, deleted_at: null });
                        replaceBrowserUrl(`/assistant/${restored.id}`);
                    }
                },
            });
        },
        [activeThread, c, t, undoToast],
    );

    const handleForceDeleteThread = useCallback(
        async (thread: ThreadSummary) => {
            const res = await fetch(`/api/v1/assistant/threads/${thread.id}/trash`, {
                method: 'DELETE',
                headers: assistantFetchHeaders(),
            });
            if (!res.ok) return;
            setTrashedThreads((prev) => prev.filter((item) => item.id !== thread.id));
            if (activeThread?.id === thread.id) {
                setActiveThread(null);
                replaceBrowserUrl('/assistant');
            }
        },
        [activeThread],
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
            // Don't start a drag when clicking the rename action button inside the row.
            if ((event.target as HTMLElement).closest('button')) return;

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
                            const undoPayload = (await undoRes.json().catch(() => ({}))) as {
                                proposal?: AssistantProposalView;
                                message?: string;
                            };
                            if (!undoRes.ok) {
                                throw new Error(undoPayload.message ?? 'undo_failed');
                            }
                            if (undoPayload.proposal) {
                                replaceProposalsInActiveThread([undoPayload.proposal]);
                            }
                        },
                    });
                }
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
                const payload = (await res.json().catch(() => ({}))) as { proposal?: AssistantProposalView };
                if (res.ok && payload.proposal) {
                    replaceProposalsInActiveThread([payload.proposal]);
                }
            } finally {
                setBusyProposalIds((prev) => {
                    const next = new Set(prev);
                    next.delete(proposal.id);
                    return next;
                });
            }
        },
        [replaceProposalsInActiveThread],
    );

    const handleApplyAllProposals = useCallback(
        async (turnId: string, editsById: Record<string, Record<string, unknown>>) => {
            setBusyApplyAllTurnId(turnId);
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

                const newlyApplied = updated.filter((p) => p.status === 'applied');
                if (newlyApplied.length > 0) {
                    undoToast({
                        message: t('proposalAppliedToast'),
                        completion: true,
                        labels: { undo: c('undo'), failed: t('proposalUndoConflict') },
                        undo: async () => {
                            const reversed: AssistantProposalView[] = [];
                            let hadError = false;
                            for (const item of [...newlyApplied].reverse()) {
                                const undoRes = await fetch(`/api/v1/assistant/proposals/${item.id}/undo`, {
                                    method: 'POST',
                                    headers: assistantFetchHeaders(),
                                });
                                const undoPayload = (await undoRes.json().catch(() => ({}))) as {
                                    proposal?: AssistantProposalView;
                                };
                                if (undoRes.ok && undoPayload.proposal) {
                                    reversed.push(undoPayload.proposal);
                                } else {
                                    hadError = true;
                                }
                            }
                            if (reversed.length > 0) {
                                replaceProposalsInActiveThread(reversed);
                            }
                            if (hadError) throw new Error('undo_failed');
                        },
                    });
                }
            } finally {
                setBusyApplyAllTurnId(null);
            }
        },
        [c, notice, replaceProposalsInActiveThread, t, undoToast],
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

    const renderThreadRow = (thread: ThreadSummary, onSelect?: () => void) => {
        const selected = !temporaryMode && activeThread?.id === thread.id;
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

        const isBeingDragged = draggingThreadId === thread.id;

        return (
            <li
                key={thread.id}
                draggable={false}
                onPointerDown={(event) => handleThreadPointerDown(thread, event)}
                className={cn(
                    'group flex min-h-10 select-none items-center gap-1 rounded-xl border border-transparent px-2.5 text-nav font-medium text-text-muted transition-all duration-150 hover:bg-[var(--nav-hover)] hover:text-text',
                    selected &&
                        !isBeingDragged &&
                        'bg-[var(--nav-selected)] text-accent hover:bg-[var(--nav-selected)]',
                    isBeingDragged && 'border-dashed border-border/60 bg-text/[0.025] opacity-35',
                )}
            >
                <Link
                    href={`/assistant/${thread.id}`}
                    draggable={false}
                    aria-current={selected ? 'page' : undefined}
                    onClick={(event) => {
                        if (suppressClickRef.current) {
                            event.preventDefault();
                            return;
                        }
                        if (temporaryMode) {
                            abortRef.current?.abort();
                            setTemporaryMode(false);
                            setTemporaryTurns([]);
                        }
                        onSelect?.();
                    }}
                    className="flex min-h-10 min-w-0 flex-1 cursor-grab items-center gap-2.5 py-1.5 text-start outline-none active:cursor-grabbing"
                >
                    <MessageSquare
                        className={cn('size-4 shrink-0', selected ? 'text-accent' : 'text-text-faint')}
                        strokeWidth={1.75}
                        aria-hidden={true}
                    />
                    <span className="min-w-0 flex-1">
                        <span className="flex items-center gap-1.5">
                            <span className="min-w-0 flex-1 truncate">{thread.title || t('untitledThread')}</span>
                            {trimmedSearch && thread.archived_at && (
                                <Archive className="size-3 shrink-0 text-text-faint" aria-hidden={true} />
                            )}
                        </span>
                        {thread.snippet && (
                            <span className="mt-0.5 block truncate text-[11px] font-normal text-text-faint">
                                {thread.snippet}
                            </span>
                        )}
                    </span>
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
                </div>
            </li>
        );
    };

    const renderTrashedRow = (thread: ThreadSummary, onSelect?: () => void) => {
        const selected = !temporaryMode && activeThread?.id === thread.id;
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
                    onClick={() => {
                        if (temporaryMode) {
                            abortRef.current?.abort();
                            setTemporaryMode(false);
                            setTemporaryTurns([]);
                        }
                        onSelect?.();
                    }}
                    className="flex min-h-10 min-w-0 flex-1 items-center gap-2.5 py-1.5 text-start outline-none"
                >
                    <MessageSquare
                        className={cn('size-4 shrink-0', selected ? 'text-accent' : 'text-text-faint')}
                        strokeWidth={1.75}
                        aria-hidden={true}
                    />
                    <span className="min-w-0 flex-1">
                        <span className="flex items-center gap-1.5">
                            <span className="min-w-0 flex-1 truncate">{thread.title || t('untitledThread')}</span>
                            {trimmedSearch && thread.archived_at && (
                                <Archive className="size-3 shrink-0 text-text-faint" aria-hidden={true} />
                            )}
                        </span>
                        {thread.snippet && (
                            <span className="mt-0.5 block truncate text-[11px] font-normal text-text-faint">
                                {thread.snippet}
                            </span>
                        )}
                    </span>
                </Link>
                <div className="flex shrink-0 items-center gap-0.5 opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100 pointer-coarse:opacity-100">
                    <button
                        type="button"
                        aria-label={t('restore')}
                        onClick={() => void handleRestoreThread(thread)}
                        className="rounded-lg p-1 text-text-muted transition-colors hover:bg-text/10 hover:text-text"
                    >
                        <RotateCcw className="size-3.5" aria-hidden={true} />
                    </button>
                    <button
                        type="button"
                        aria-label={t('deleteForever')}
                        onClick={() => void handleForceDeleteThread(thread)}
                        className="rounded-lg p-1 text-text-muted transition-colors hover:bg-danger/10 hover:text-danger"
                    >
                        <Trash2 className="size-3.5" aria-hidden={true} />
                    </button>
                </div>
            </li>
        );
    };

    const renderRailList = (onSelect?: () => void) => (
        <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
            <Button
                className="create-action mb-1.5 w-full shrink-0"
                onClick={() => {
                    setRailView('conversations');
                    setSearchQuery('');
                    void handleNewConversation();
                }}
            >
                <Plus aria-hidden={true} />
                <span>{t('newConversation')}</span>
            </Button>

            <button
                type="button"
                aria-pressed={temporaryMode}
                onClick={() => {
                    setRailView('conversations');
                    setSearchQuery('');
                    handleStartTemporaryChat();
                }}
                className={cn(
                    'mb-2 flex h-9 w-full shrink-0 cursor-pointer items-center justify-center gap-2 rounded-xl border border-border/55 px-3 text-xs font-medium text-text-muted transition-colors hover:border-border hover:bg-[var(--nav-hover)] hover:text-text focus-visible:outline-2 focus-visible:outline-accent',
                    temporaryMode &&
                        'border-accent/30 bg-[var(--nav-selected)] text-accent hover:bg-[var(--nav-selected)]',
                )}
            >
                <EyeOff className="size-3.5 shrink-0" aria-hidden={true} />
                <span>{t('temporaryChat')}</span>
            </button>

            {/* Search bar across conversation titles and message contents */}
            <div className="relative mb-2 shrink-0">
                <Search
                    className="pointer-events-none absolute top-1/2 start-2.5 size-3.5 -translate-y-1/2 text-text-faint"
                    aria-hidden={true}
                />
                <input
                    type="search"
                    value={searchQuery}
                    onChange={(e) => setSearchQuery(e.target.value)}
                    placeholder={t('searchPlaceholder')}
                    aria-label={t('searchPlaceholder')}
                    className="h-9 w-full rounded-xl border border-border/55 bg-surface/60 ps-8 pe-7 text-xs text-text placeholder:text-text-faint transition-colors focus:border-accent/55 focus:bg-surface focus:outline-none"
                />
                {searchQuery && (
                    <button
                        type="button"
                        aria-label={c('clear')}
                        onClick={() => setSearchQuery('')}
                        className="absolute top-1/2 end-1.5 flex size-6 -translate-y-1/2 cursor-pointer items-center justify-center rounded-lg text-text-faint transition-colors hover:bg-text/10 hover:text-text"
                    >
                        <X className="size-3.5" aria-hidden={true} />
                    </button>
                )}
            </div>

            <div className="min-h-0 flex-1 overflow-y-auto pt-1">
                {trimmedSearch ? (
                    <>
                        <div className="mb-1 flex items-center justify-between px-3">
                            <h2 className="text-meta font-medium text-text-faint">{t('searchResults')}</h2>
                            <CountCircle
                                className={cn(
                                    !searchResults || searchResults.length === 0 ? 'bg-transparent' : 'bg-text/[0.06]',
                                )}
                            >
                                {count(searchResults?.length ?? 0)}
                            </CountCircle>
                        </div>

                        {searching && searchResults === null ? (
                            <p className="px-3 py-4 text-xs text-text-muted">{c('loading')}</p>
                        ) : !searchResults || searchResults.length === 0 ? (
                            <p className="px-3 py-4 text-xs text-text-muted">{t('searchEmpty')}</p>
                        ) : (
                            <ul className="grid gap-0.5">
                                {searchResults.map((thread) => renderThreadRow(thread, onSelect))}
                            </ul>
                        )}
                    </>
                ) : railView === 'trash' ? (
                    <>
                        <div className="mb-1.5 flex items-center justify-between px-2">
                            <button
                                type="button"
                                onClick={() => setRailView('conversations')}
                                className="flex cursor-pointer items-center gap-1.5 rounded-lg px-1 py-0.5 text-meta font-medium text-text-faint transition-colors hover:text-text"
                            >
                                <ArrowLeft className="size-3.5 rtl:rotate-180" aria-hidden={true} />
                                <span>{t('trash')}</span>
                            </button>
                            <CountCircle
                                className={cn(trashedThreads.length === 0 ? 'bg-transparent' : 'bg-text/[0.06]')}
                            >
                                {count(trashedThreads.length)}
                            </CountCircle>
                        </div>

                        {trashedThreads.length === 0 ? (
                            <p className="px-3 py-4 text-xs text-text-muted">{t('emptyTrash')}</p>
                        ) : (
                            <ul className="grid gap-0.5">
                                {trashedThreads.map((thread) => renderTrashedRow(thread, onSelect))}
                            </ul>
                        )}
                    </>
                ) : railView === 'archived' ? (
                    <>
                        <div className="mb-1.5 flex items-center justify-between px-2">
                            <button
                                type="button"
                                onClick={() => setRailView('conversations')}
                                className="flex cursor-pointer items-center gap-1.5 rounded-lg px-1 py-0.5 text-meta font-medium text-text-faint transition-colors hover:text-text"
                            >
                                <ArrowLeft className="size-3.5 rtl:rotate-180" aria-hidden={true} />
                                <span>{t('archivedConversations')}</span>
                            </button>
                            <CountCircle
                                className={cn(archivedThreads.length === 0 ? 'bg-transparent' : 'bg-text/[0.06]')}
                            >
                                {count(archivedThreads.length)}
                            </CountCircle>
                        </div>

                        {archivedThreads.length === 0 ? (
                            <p className="px-3 py-4 text-xs text-text-muted">{t('emptyArchived')}</p>
                        ) : (
                            <ul className="grid gap-0.5">
                                {archivedThreads.map((thread) => renderThreadRow(thread, onSelect))}
                            </ul>
                        )}
                    </>
                ) : (
                    <>
                        <div className="mb-1 flex items-center justify-between px-3">
                            <h2 className="text-meta font-medium text-text-faint">{t('conversations')}</h2>
                            <CountCircle className={cn(threads.length === 0 ? 'bg-transparent' : 'bg-text/[0.06]')}>
                                {count(threads.length)}
                            </CountCircle>
                        </div>

                        {threads.length === 0 ? (
                            <p className="px-3 py-4 text-xs text-text-muted">{t('emptyThreads')}</p>
                        ) : (
                            <ul className="grid gap-0.5">
                                {threads.map((thread) => renderThreadRow(thread, onSelect))}
                            </ul>
                        )}
                    </>
                )}
            </div>

            {/* Archived & Trash pinned at the absolute bottom of the secondary menu — magnetic drag targets */}
            <div className="mt-2 grid shrink-0 gap-1 border-t border-border/50 pt-2">
                <button
                    ref={registerArchiveTarget}
                    type="button"
                    aria-pressed={!trimmedSearch && railView === 'archived'}
                    onClick={() => {
                        setSearchQuery('');
                        setRailView((prev) => (prev === 'archived' ? 'conversations' : 'archived'));
                    }}
                    className={cn(
                        'flex h-9 w-full cursor-pointer items-center justify-between gap-2 rounded-xl border border-transparent px-3 text-nav font-medium text-text-muted transition-all duration-200 ease-out hover:bg-[var(--nav-hover)] hover:text-text focus-visible:outline-2 focus-visible:outline-accent',
                        !trimmedSearch &&
                            railView === 'archived' &&
                            !draggingCanArchive &&
                            'bg-[var(--nav-selected)] text-accent hover:bg-[var(--nav-selected)]',
                        draggingCanArchive &&
                            !archiveDropActive &&
                            'border-dashed border-accent/40 bg-accent/[0.06] text-accent/90',
                        archiveDropActive &&
                            'scale-[1.03] border-accent/70 bg-accent/15 text-accent shadow-[0_0_0_3px_color-mix(in_oklab,var(--color-accent)_14%,transparent)]',
                        bouncingTarget === 'archive' && 'scale-[1.04] bg-accent/15 text-accent',
                    )}
                >
                    <span className="flex min-w-0 items-center gap-2.5">
                        <Archive
                            className={cn(
                                'size-4 shrink-0 transition-transform duration-200 ease-out',
                                draggingCanArchive || archiveDropActive || bouncingTarget === 'archive'
                                    ? 'text-accent'
                                    : !trimmedSearch && railView === 'archived'
                                      ? 'text-accent'
                                      : 'text-text-faint',
                                archiveDropActive && '-rotate-6 scale-115',
                                bouncingTarget === 'archive' && 'scale-115',
                            )}
                            strokeWidth={1.75}
                            aria-hidden={true}
                        />
                        <span className="truncate">
                            {archiveDropActive ? t('dropToArchive') : t('archivedConversations')}
                        </span>
                    </span>
                    <CountCircle
                        className={cn(
                            'transition-all duration-200',
                            archivedThreads.length === 0 ? 'bg-transparent' : 'bg-text/[0.06]',
                            (draggingCanArchive || archiveDropActive || bouncingTarget === 'archive') &&
                                'bg-accent/15 text-accent',
                            bouncingTarget === 'archive' && 'scale-110',
                        )}
                    >
                        {count(archivedThreads.length)}
                    </CountCircle>
                </button>

                <button
                    ref={registerTrashTarget}
                    type="button"
                    aria-pressed={!trimmedSearch && railView === 'trash'}
                    onClick={() => {
                        setSearchQuery('');
                        setRailView((prev) => (prev === 'trash' ? 'conversations' : 'trash'));
                    }}
                    className={cn(
                        'flex h-9 w-full cursor-pointer items-center justify-between gap-2 rounded-xl border border-transparent px-3 text-nav font-medium text-text-muted transition-all duration-200 ease-out hover:bg-[var(--nav-hover)] hover:text-text focus-visible:outline-2 focus-visible:outline-accent',
                        !trimmedSearch &&
                            railView === 'trash' &&
                            !draggingThreadId &&
                            'bg-[var(--nav-selected)] text-accent hover:bg-[var(--nav-selected)]',
                        draggingThreadId &&
                            !trashDropActive &&
                            'border-dashed border-danger/45 bg-danger/[0.06] text-danger/90',
                        trashDropActive &&
                            'scale-[1.03] border-danger/75 bg-danger/15 text-danger shadow-[0_0_0_3px_color-mix(in_oklab,var(--color-danger)_14%,transparent)]',
                        bouncingTarget === 'trash' && 'scale-[1.04] bg-danger/15 text-danger',
                    )}
                >
                    <span className="flex min-w-0 items-center gap-2.5">
                        <Trash2
                            className={cn(
                                'size-4 shrink-0 transition-transform duration-200 ease-out',
                                draggingThreadId || trashDropActive || bouncingTarget === 'trash'
                                    ? 'text-danger'
                                    : !trimmedSearch && railView === 'trash'
                                      ? 'text-accent'
                                      : 'text-text-faint',
                                trashDropActive && '-rotate-12 scale-115',
                                bouncingTarget === 'trash' && 'scale-115',
                            )}
                            strokeWidth={1.75}
                            aria-hidden={true}
                        />
                        <span className="truncate">{trashDropActive ? t('dropToTrash') : t('trash')}</span>
                    </span>
                    <CountCircle
                        className={cn(
                            'transition-all duration-200',
                            trashedThreads.length === 0 ? 'bg-transparent' : 'bg-text/[0.06]',
                            (draggingThreadId || trashDropActive || bouncingTarget === 'trash') &&
                                'bg-danger/15 text-danger',
                            bouncingTarget === 'trash' && 'scale-110',
                        )}
                    >
                        {count(trashedThreads.length)}
                    </CountCircle>
                </button>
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
                                    className={cn(
                                        'flex h-full w-full items-center gap-2.5 rounded-xl border px-3 text-nav font-medium backdrop-blur-md transition-all duration-150 ease-out',
                                        floatingDrag.settling === 'trash'
                                            ? 'scale-50 border-danger/70 bg-danger/20 text-danger opacity-0 shadow-none'
                                            : floatingDrag.settling === 'archive'
                                              ? 'scale-50 border-accent/70 bg-accent/20 text-accent opacity-0 shadow-none'
                                              : floatingDrag.settling === 'return'
                                                ? 'scale-100 rotate-0 border-border/60 bg-surface/95 text-text shadow-md'
                                                : floatingDrag.overTarget === 'trash'
                                                  ? 'scale-[0.94] rotate-0 border-danger/65 bg-danger/15 text-danger shadow-[0_14px_30px_-10px_rgba(239,68,68,0.35)]'
                                                  : floatingDrag.overTarget === 'archive'
                                                    ? 'scale-[0.94] rotate-0 border-accent/65 bg-accent/15 text-accent shadow-[0_14px_30px_-10px_rgba(59,130,246,0.28)]'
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
                                    ) : (
                                        <MessageSquare className="size-4 shrink-0 text-accent" strokeWidth={1.75} />
                                    )}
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
