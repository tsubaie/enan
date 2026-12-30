import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslations } from 'use-intl';

import { useNotice, useUndoToast } from '@/components/Toast';
import type { Ended } from './call/voice-session';
import {
    assistantFetchHeaders,
    type StreamCallbacks,
    streamAssistantMessage,
    streamTemporaryAssistantMessage,
    type TemporaryHistoryItem,
} from './stream';
import type {
    AssistantProposalView,
    ContextPillView,
    ThreadDetail,
    ThreadSummary,
    ToolActivityStep,
    TurnView,
} from './types';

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

/** What was typed and not sent, by reader and chat. Gone with the browser tab. */
const drafts = new Map<string, string>();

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

type Options = {
    initial?: ThreadDetail | null;
    /** ASST-B08: a private chat, which is never stored. */
    temporary?: boolean;
    /** ASST-B16: the record the next question is about. The chat takes it on when the question is sent. */
    about?: ContextPillView | null;
    /** ASST-B20: whose unsent words are kept while they are on another page; nobody's when left out. */
    draftsOf?: string | undefined;
    /** The saved chat on its way here, whose unsent words are shown before it arrives. */
    awaited?: string | null;
    /** Reads the awaited chat, and says whether the server could answer. */
    load?: (threadId: string) => Promise<boolean>;
    created?: (thread: ThreadSummary) => void;
    titled?: (threadId: string, title: string) => void;
    applied?: () => void;
    /** A change was taken back, so the chat's cards have to be read again. */
    undone: () => void;
};

/** One chat with the Assistant: its questions, the reply being written and its cards. The page and the panel share it. */
export function useChat({
    initial = null,
    temporary = false,
    about = null,
    draftsOf,
    awaited = null,
    ...listeners
}: Options) {
    const t = useTranslations('assistant');
    const c = useTranslations('common');
    const undoToast = useUndoToast();
    const notice = useNotice();
    const on = useRef(listeners);
    useEffect(() => {
        on.current = listeners;
    });

    const [activeThread, setActiveThread] = useState<ThreadDetail | null>(initial);
    const [temporaryTurns, setTemporaryTurns] = useState<TurnView[]>([]);

    const draftKey = draftsOf && !temporary ? `${draftsOf}:${activeThread?.id ?? awaited ?? 'new'}` : null;
    const [draft, showDraft] = useState(() => (draftKey && drafts.get(draftKey)) || '');
    // Each chat has its own, so another chat brings its words with it.
    const [draftShown, setDraftShown] = useState(draftKey);
    if (draftShown !== draftKey) {
        setDraftShown(draftKey);
        showDraft((draftKey && drafts.get(draftKey)) || '');
    }
    const setDraft = useCallback(
        (value: string) => {
            showDraft(value);
            if (!draftKey) return;
            if (value) drafts.set(draftKey, value);
            else drafts.delete(draftKey);
        },
        [draftKey],
    );
    const [streaming, setStreaming] = useState(false);
    const [streamingText, setStreamingText] = useState('');
    const [streamingSteps, setStreamingSteps] = useState<ToolActivityStep[]>([]);
    const [errorMessage, setErrorMessage] = useState<string | null>(null);
    const [lastFailedPrompt, setLastFailedPrompt] = useState<string | null>(null);

    const [busyProposalIds, setBusyProposalIds] = useState<Set<string>>(() => new Set());
    const [busyApplyAllTurnId, setBusyApplyAllTurnId] = useState<string | null>(null);

    /** ASST-C07: a voice call is in the place of the chat. */
    const [calling, setCalling] = useState(false);

    const replyRef = useRef<Reply | null>(null);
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
        // Another place may be showing it by now.
        if (replyRef.current?.view === view) replyRef.current.view = null;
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
            if (reply.view === view) reply.view = null;
            // A private reply has nowhere to come back to.
            if (!reply.threadId) reply.controller.abort();
        },
        [view],
    );

    /** Leaves the chat on screen for another, or for a new one. */
    const leave = useCallback(() => {
        // ASST-B04: a saved chat's answer goes on being written; a private one has nowhere to come back to.
        if (replyRef.current?.threadId) detachReply();
        else dropReply();
        setErrorMessage(null);
        setLastFailedPrompt(null);
        // A chat that keeps its words has them on return.
        if (!draftKey) showDraft('');
        setTemporaryTurns([]);
        setCalling(false);
    }, [detachReply, draftKey, dropReply]);

    const ensureThread = useCallback(
        async (signal: AbortSignal): Promise<ThreadDetail | null> => {
            const moved = about && about.id !== activeThread?.context?.id;
            if (activeThread && !moved) return activeThread;
            const res = await fetch(`/api/v1/assistant/threads${activeThread ? `/${activeThread.id}` : ''}`, {
                method: activeThread ? 'PATCH' : 'POST',
                headers: assistantFetchHeaders(),
                body: JSON.stringify(
                    about ? { context_entity_type: about.entity_type, context_entity_id: about.id } : {},
                ),
                signal,
            });
            if (!res.ok) {
                const payload = (await res.json().catch(() => ({}))) as { message?: string };
                setErrorMessage(payload.message ?? t('networkError'));
                return null;
            }
            const payload = (await res.json()) as { thread: ThreadSummary };
            const ready: ThreadDetail = { ...payload.thread, turns: activeThread?.turns ?? [] };
            setActiveThread(ready);
            if (!activeThread) on.current.created?.(payload.thread);
            return ready;
        },
        [about, activeThread, t],
    );

    const send = useCallback(
        async (message: string) => {
            // Set before anything is awaited, so a second Enter finds it and sends nothing.
            if (replyRef.current) return;
            // ASST-B16: sent before its chat is here, the question would start a new one. Its words wait in the box.
            if (awaited && !activeThread) {
                if (!draft) setDraft(message);
                setErrorMessage(null);
                if (!(await on.current.load?.(awaited))) setErrorMessage(t('networkError'));
                return;
            }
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
                const target = temporary ? null : await ensureThread(controller.signal);
                if (!temporary && !target) return;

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
                        on.current.titled?.(target.id, thread_title);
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
        [activeThread, awaited, draft, ensureThread, setDraft, t, temporary, temporaryTurns, view],
    );

    const stop = useCallback(() => {
        replyRef.current?.controller.abort();
    }, []);

    const retry = useCallback(() => {
        if (!lastFailedPrompt) return;
        const prompt = lastFailedPrompt;
        setLastFailedPrompt(null);
        void send(prompt);
    }, [lastFailedPrompt, send]);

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

    const showCall = useCallback(
        (threadId: string, turn: TurnView) =>
            view.turns(threadId, (turns) =>
                turns.some((item) => item.id === turn.id)
                    ? turns.map((item) => (item.id === turn.id ? turn : item))
                    : [...turns, turn],
            ),
        [view],
    );

    const showApplied = useCallback(
        (applied: AssistantProposalView) => {
            on.current.applied?.();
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
                    on.current.undone();
                },
            });
        },
        [c, t, undoToast],
    );

    const applyProposal = useCallback(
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

                if (payload.proposal) showApplied(payload.proposal);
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
        [notice, replaceProposalsInActiveThread, showApplied, t],
    );

    const discardProposal = useCallback(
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

    const applyAllProposals = useCallback(
        async (turnId: string, editsById: Record<string, Record<string, unknown>>, only?: string[]) => {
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
                    body: JSON.stringify({ edits_by_id: editsById, only }),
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
                    on.current.applied?.();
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
                            on.current.undone();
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

    return {
        activeThread,
        setActiveThread,
        dropReply,
        resumeReply,
        leave,
        send,
        /** What the thread view shows and does, the same wherever the chat is. */
        view: {
            turns: temporary ? temporaryTurns : (activeThread?.turns ?? []),
            draft,
            onDraftChange: setDraft,
            streaming,
            streamingText,
            streamingSteps,
            errorMessage,
            canRetry: Boolean(lastFailedPrompt),
            onSend: (message: string) => void send(message),
            onStop: stop,
            onRetry: retry,
            busyProposalIds,
            busyApplyAllTurnId,
            onApplyProposal: (proposal: AssistantProposalView, edits?: Record<string, unknown>) =>
                void applyProposal(proposal, edits),
            onDiscardProposal: (proposal: AssistantProposalView) => void discardProposal(proposal),
            onApplyAllProposals: (turnId: string, edits: Record<string, Record<string, unknown>>, only?: string[]) =>
                void applyAllProposals(turnId, edits, only),
        },
        calling,
        /** Nothing while an answer is written, or before the chat it would belong to is here. */
        startCall: temporary || (awaited && !activeThread) ? undefined : () => setCalling(!replyRef.current),
        /** What a voice call in this chat needs and changes, the same wherever the chat is. */
        call: {
            thread: async () => (await ensureThread(new AbortController().signal))?.id ?? null,
            onFound: showCall,
            onApplied: showApplied,
            onEnded: (threadId: string, { turn, thread_title }: Ended) => {
                if (turn) showCall(threadId, turn);
                setActiveThread((prev) =>
                    prev && prev.id === threadId ? { ...prev, title: thread_title || prev.title } : prev,
                );
                on.current.titled?.(threadId, thread_title);
            },
            onClose: () => setCalling(false),
        },
    };
}
