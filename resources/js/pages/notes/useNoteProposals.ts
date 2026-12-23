import { router } from '@inertiajs/react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslations } from 'use-intl';

import type { ProposalBatch, ProposalCard } from '@/components/ai/ProposalReviewPanel';
import { useNotice } from '@/components/Toast';
import type { RecordApi } from '@/entity/core/types';

import { jsonHeaders, readErrorCode } from './ai-fetch';
import type { NotePatch, NoteRecord } from './types';

export type NotePlanMode = 'extract_tasks_and_decisions' | 'suggest_tags' | 'minutes_follow_ups';

export function useNoteProposals(
    note: NoteRecord,
    api: RecordApi<NotePatch>,
    flushDraft: () => string | null,
    draftDirty: boolean,
    aiEnabled: boolean,
) {
    const t = useTranslations('notes');
    const notice = useNotice();

    const [open, setOpen] = useState(false);
    const [mode, setMode] = useState<NotePlanMode>('extract_tasks_and_decisions');
    const [batch, setBatch] = useState<ProposalBatch | null>(null);
    const [proposals, setProposals] = useState<ProposalCard[]>([]);
    const [selectedIds, setSelectedIds] = useState<Set<string>>(() => new Set());
    const [loading, setLoading] = useState(false);
    const [committing, setCommitting] = useState(false);
    const [error, setError] = useState<string | null>(null);

    const abortRef = useRef<AbortController | null>(null);
    const noteRef = useRef(note);
    noteRef.current = note;

    const mapErrorCode = useCallback(
        (code: string | undefined) => {
            if (!code) return t('aiPlanFailed');
            try {
                return t(`aiError_${code}` as never);
            } catch {
                return t('aiPlanFailed');
            }
        },
        [t],
    );

    const applyBatch = useCallback((next: ProposalBatch | null) => {
        setBatch(next);
        const items = next?.proposals ?? [];
        setProposals(items);
        setSelectedIds(new Set(items.filter((item) => item.default_selected).map((item) => item.id)));
    }, []);

    // Load any saved pending proposals for this note when switching notes (`AI-B08` Save for later).
    useEffect(() => {
        abortRef.current?.abort();
        abortRef.current = null;
        setOpen(false);
        setLoading(false);
        setCommitting(false);
        setError(null);
        applyBatch(null);

        if (!aiEnabled || note.deleted_at !== null || note.can_edit === false) return;

        const controller = new AbortController();
        void fetch(`/notes/${note.id}/ai/proposals`, {
            credentials: 'same-origin',
            headers: { Accept: 'application/json' },
            signal: controller.signal,
        })
            .then(async (response) => {
                if (!response.ok) return;
                const saved = (await response.json()) as ProposalBatch | null;
                if (saved && saved.proposals.some((item) => item.status === 'pending')) {
                    applyBatch(saved);
                }
            })
            .catch(() => {});

        return () => controller.abort();
    }, [note.id, note.deleted_at, note.can_edit, aiEnabled, applyBatch]);

    const draft = useCallback(
        (nextMode: NotePlanMode) => {
            setMode(nextMode);
            setOpen(true);
            setError(null);

            const flushed = flushDraft();
            api.settled(() => {
                const latestRevision = api.revision();
                const latestContent = flushed ?? noteRef.current.content ?? '';
                if (!latestContent.trim()) {
                    setError(t('aiError_empty'));
                    return;
                }

                abortRef.current?.abort();
                const controller = new AbortController();
                abortRef.current = controller;
                setLoading(true);

                void fetch(`/notes/${noteRef.current.id}/ai/proposals`, {
                    method: 'POST',
                    credentials: 'same-origin',
                    headers: jsonHeaders(),
                    body: JSON.stringify({ revision: latestRevision, mode: nextMode }),
                    signal: controller.signal,
                })
                    .then(async (response) => {
                        if (!response.ok) {
                            setError(mapErrorCode(await readErrorCode(response)));
                            return;
                        }
                        const next = (await response.json()) as ProposalBatch;
                        applyBatch(next);
                    })
                    .catch((err: unknown) => {
                        if (err instanceof DOMException && err.name === 'AbortError') return;
                        setError(t('aiPlanFailed'));
                    })
                    .finally(() => {
                        if (abortRef.current === controller) {
                            setLoading(false);
                        }
                    });
            });
        },
        [api, applyBatch, flushDraft, mapErrorCode, t],
    );

    const toggleSelect = useCallback((id: string) => {
        setSelectedIds((current) => {
            const next = new Set(current);
            if (next.has(id)) {
                next.delete(id);
            } else {
                next.add(id);
            }
            return next;
        });
    }, []);

    const selectAll = useCallback((ids: string[]) => {
        setSelectedIds(new Set(ids));
    }, []);

    const updatePayload = useCallback((id: string, payload: Record<string, unknown>) => {
        setProposals((current) => current.map((item) => (item.id === id ? { ...item, payload } : item)));
        const tags = Array.isArray(payload.tags) ? (payload.tags as { selected?: boolean }[]) : null;
        const emptyTagSelection = tags !== null && tags.every((tag) => !tag.selected);

        setSelectedIds((current) => {
            if (emptyTagSelection) {
                if (!current.has(id)) return current;
                const next = new Set(current);
                next.delete(id);
                return next;
            }
            if (current.has(id)) return current;
            const next = new Set(current);
            next.add(id);
            return next;
        });
    }, []);

    const dismiss = useCallback(
        async (id: string) => {
            setError(null);
            try {
                const response = await fetch(`/ai/proposals/${id}`, {
                    method: 'DELETE',
                    credentials: 'same-origin',
                    headers: jsonHeaders(),
                });
                if (!response.ok) {
                    setError(mapErrorCode(await readErrorCode(response)));
                    return;
                }
                setProposals((current) => current.filter((item) => item.id !== id));
                setSelectedIds((current) => {
                    const next = new Set(current);
                    next.delete(id);
                    return next;
                });
            } catch {
                setError(t('aiPlanFailed'));
            }
        },
        [mapErrorCode, t],
    );

    const commit = useCallback(async () => {
        if (!batch || committing) return;
        const selected = proposals.filter((item) => item.status === 'pending' && selectedIds.has(item.id));
        if (selected.length === 0) return;

        setCommitting(true);
        setError(null);

        try {
            const response = await fetch('/ai/proposals/commits', {
                method: 'POST',
                credentials: 'same-origin',
                headers: jsonHeaders(),
                body: JSON.stringify({
                    run_id: batch.run_id,
                    items: selected.map((item) => ({
                        id: item.id,
                        payload: item.payload,
                        source_revision: item.kind === 'note_tags' ? noteRef.current.revision : undefined,
                    })),
                }),
            });
            if (!response.ok) {
                setError(mapErrorCode(await readErrorCode(response)));
                return;
            }
            const result = (await response.json()) as {
                committed: { proposal_id: string; entity_type: string; entity_id: string }[];
                note_revisions?: Record<string, number>;
            };
            const committedMap = new Map(result.committed.map((row) => [row.proposal_id, row]));
            const updatedRevision = result.note_revisions?.[noteRef.current.id];
            if (typeof updatedRevision === 'number') {
                setBatch((current) => (current ? { ...current, source_revision: updatedRevision } : current));
            }

            setProposals((current) =>
                current.map((item) => {
                    const done = committedMap.get(item.id);
                    if (!done) return item;
                    return {
                        ...item,
                        status: 'approved',
                        result_entity_type: done.entity_type,
                        result_entity_id: done.entity_id,
                    };
                }),
            );
            setSelectedIds((current) => {
                const next = new Set(current);
                for (const row of result.committed) {
                    next.delete(row.proposal_id);
                }
                return next;
            });

            notice(t('aiCommittedToast', { count: result.committed.length }));
            router.reload({ only: ['detail', 'notes', 'counts', 'tags'] });
        } catch {
            setError(t('aiPlanFailed'));
        } finally {
            setCommitting(false);
        }
    }, [batch, committing, mapErrorCode, notice, proposals, selectedIds, t]);

    const pendingCount = proposals.filter((item) => item.status === 'pending').length;
    const hasPendingTagProposal = proposals.some((item) => item.status === 'pending' && item.kind === 'note_tags');
    const stale =
        open &&
        batch?.source_revision != null &&
        hasPendingTagProposal &&
        (draftDirty || note.revision !== batch.source_revision);

    return {
        open,
        setOpen,
        mode,
        proposals,
        selectedIds,
        pendingCount,
        loading,
        committing,
        stale,
        error,
        draft,
        redraft: () => draft(mode),
        toggleSelect,
        selectAll,
        updatePayload,
        dismiss,
        commit,
        saveForLater: () => setOpen(false),
    };
}
