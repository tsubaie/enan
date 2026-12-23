import { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslations } from 'use-intl';

import type { ImproveApplyMode, ParticipantDiff } from '@/components/markdown/NoteImprovePanel';
import { SaveError, useAction } from '@/entity/adapter/useAction';
import type { RecordApi } from '@/entity/core/types';

import type { NotePatch, NoteRecord } from './types';

export type NoteImprovePreset = 'minutes' | 'clean_up' | 'summarize' | 'translate';

export type ImproveRequest = {
    preset: NoteImprovePreset;
    targetLocale?: 'en' | 'ar';
};

type Snapshot = {
    sourceRevision: number;
    sourceContent: string;
    sourceHtml: string | null;
    output: string;
    outputHtml: string | null;
    participantsByMode: Record<ImproveApplyMode, ParticipantDiff>;
};

function readXsrfToken(): string | null {
    const match = document.cookie.match(/(?:^|;\s*)XSRF-TOKEN=([^;]+)/u);
    return match ? decodeURIComponent(match[1]) : null;
}

function parseSseFrames(buffer: string): { frames: { event: string; data: string }[]; rest: string } {
    const normalized = buffer.replace(/\r\n/gu, '\n');
    const chunks = normalized.split('\n\n');
    const rest = chunks.pop() ?? '';
    const frames: { event: string; data: string }[] = [];

    for (const chunk of chunks) {
        if (!chunk.trim()) continue;
        let event = 'message';
        const dataLines: string[] = [];
        for (const line of chunk.split('\n')) {
            if (line.startsWith('event:')) {
                event = line.slice(6).trim();
            } else if (line.startsWith('data:')) {
                dataLines.push(line.slice(5).trimStart());
            }
        }
        if (dataLines.length > 0) {
            frames.push({ event, data: dataLines.join('\n') });
        }
    }

    return { frames, rest };
}

function jsonHeaders(): Record<string, string> {
    const headers: Record<string, string> = {
        'Content-Type': 'application/json',
        Accept: 'application/json',
    };
    const token = readXsrfToken();
    if (token) {
        headers['X-XSRF-TOKEN'] = token;
    }
    return headers;
}

async function readErrorCode(response: Response): Promise<string | undefined> {
    try {
        const payload = (await response.json()) as { errors?: Record<string, string | string[]> };
        const first = Object.values(payload.errors ?? {})[0];
        return Array.isArray(first) ? first[0] : first;
    } catch {
        return undefined;
    }
}

export function useNoteImprove(
    note: NoteRecord,
    api: RecordApi<NotePatch>,
    flushDraft: () => string | null,
    draftDirty: boolean,
) {
    const t = useTranslations('notes');
    const act = useAction('notes');

    const [open, setOpen] = useState(false);
    const [request, setRequest] = useState<ImproveRequest | null>(null);
    const [sourceRevision, setSourceRevision] = useState<number | null>(null);
    const [sourceContent, setSourceContent] = useState('');
    const [sourceHtml, setSourceHtml] = useState<string | null>(null);
    const [proposed, setProposed] = useState('');
    const [proposedHtml, setProposedHtml] = useState<string | null>(null);
    const [streaming, setStreaming] = useState(false);
    const [complete, setComplete] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [applying, setApplying] = useState(false);
    const [mode, setMode] = useState<ImproveApplyMode>('replace');
    const [participants, setParticipants] = useState<ParticipantDiff | null>(null);
    const [participantsChecking, setParticipantsChecking] = useState(false);
    const [confirmedParticipants, setConfirmedParticipants] = useState(false);

    const abortRef = useRef<AbortController | null>(null);
    const previewAbortRef = useRef<AbortController | null>(null);
    const lastCompleteRef = useRef<Snapshot | null>(null);
    const editedRef = useRef(false);
    const noteRef = useRef(note);
    noteRef.current = note;
    const modeRef = useRef(mode);
    modeRef.current = mode;

    const mapErrorCode = useCallback(
        (code: string | undefined) => {
            if (!code) return t('aiImproveFailed');
            try {
                return t(`aiError_${code}` as never);
            } catch {
                return t('aiImproveFailed');
            }
        },
        [t],
    );

    const reset = useCallback(() => {
        abortRef.current?.abort();
        abortRef.current = null;
        previewAbortRef.current?.abort();
        previewAbortRef.current = null;
        lastCompleteRef.current = null;
        editedRef.current = false;
        setOpen(false);
        setRequest(null);
        setSourceRevision(null);
        setSourceContent('');
        setSourceHtml(null);
        setProposed('');
        setProposedHtml(null);
        setStreaming(false);
        setComplete(false);
        setError(null);
        setApplying(false);
        setMode('replace');
        setParticipants(null);
        setParticipantsChecking(false);
        setConfirmedParticipants(false);
    }, []);

    // Switching to another note always discards any in-flight preview cleanly.
    useEffect(() => reset, [note.id, reset]);

    const runStream = useCallback(
        async (nextRequest: ImproveRequest, revision: number, originalContent: string, originalHtml: string | null) => {
            abortRef.current?.abort();
            previewAbortRef.current?.abort();
            previewAbortRef.current = null;
            const controller = new AbortController();
            abortRef.current = controller;

            setOpen(true);
            setRequest(nextRequest);
            setSourceRevision(revision);
            setSourceContent(originalContent);
            setSourceHtml(originalHtml);
            setStreaming(true);
            setComplete(false);
            setError(null);
            setParticipantsChecking(false);
            setConfirmedParticipants(false);
            editedRef.current = false;
            setProposed('');
            setProposedHtml(null);

            const restoreLastCompleteOnError = (message: string) => {
                setStreaming(false);
                setError(message);
                const previous = lastCompleteRef.current;
                if (previous) {
                    setSourceRevision(previous.sourceRevision);
                    setSourceContent(previous.sourceContent);
                    setSourceHtml(previous.sourceHtml);
                    setProposed(previous.output);
                    setProposedHtml(previous.outputHtml);
                    setParticipants(previous.participantsByMode[modeRef.current]);
                    setComplete(true);
                } else {
                    setComplete(false);
                }
            };

            try {
                const headers = jsonHeaders();
                headers.Accept = 'text/event-stream, application/json';

                const response = await fetch(`/notes/${noteRef.current.id}/ai/improvements`, {
                    method: 'POST',
                    credentials: 'same-origin',
                    headers,
                    body: JSON.stringify({
                        revision,
                        preset: nextRequest.preset,
                        ...(nextRequest.targetLocale ? { target_locale: nextRequest.targetLocale } : {}),
                    }),
                    signal: controller.signal,
                });

                if (!response.ok) {
                    restoreLastCompleteOnError(mapErrorCode(await readErrorCode(response)));
                    return;
                }

                if (!response.body) {
                    restoreLastCompleteOnError(t('aiImproveFailed'));
                    return;
                }

                const reader = response.body.getReader();
                const decoder = new TextDecoder();
                let buffer = '';
                let streamed = '';
                let finished = false;

                while (true) {
                    const { value, done } = await reader.read();
                    if (done) break;
                    buffer += decoder.decode(value, { stream: true });
                    const { frames, rest } = parseSseFrames(buffer);
                    buffer = rest;

                    for (const frame of frames) {
                        const data = JSON.parse(frame.data) as Record<string, unknown>;
                        if (frame.event === 'text_delta' && typeof data.delta === 'string') {
                            streamed += data.delta;
                            setProposed(streamed);
                        } else if (frame.event === 'finished') {
                            finished = true;
                            const output = typeof data.output === 'string' ? data.output : streamed;
                            const outputHtml = typeof data.output_html === 'string' ? data.output_html : null;
                            const participantsPayload = data.participants as
                                | { replace?: ParticipantDiff; append?: ParticipantDiff }
                                | undefined;
                            const byMode: Record<ImproveApplyMode, ParticipantDiff> = {
                                replace: participantsPayload?.replace ?? {
                                    added: [],
                                    removed: [],
                                    can_change_participants: noteRef.current.can_edit !== false,
                                },
                                append: participantsPayload?.append ?? {
                                    added: [],
                                    removed: [],
                                    can_change_participants: noteRef.current.can_edit !== false,
                                },
                            };
                            lastCompleteRef.current = {
                                sourceRevision: revision,
                                sourceContent: originalContent,
                                sourceHtml: originalHtml,
                                output,
                                outputHtml,
                                participantsByMode: byMode,
                            };
                            setProposed(output);
                            setProposedHtml(outputHtml);
                            setParticipants(byMode[modeRef.current]);
                            setComplete(true);
                            setStreaming(false);
                        } else if (frame.event === 'error') {
                            const code = typeof data.code === 'string' ? data.code : undefined;
                            restoreLastCompleteOnError(mapErrorCode(code));
                            return;
                        }
                    }
                }

                if (!finished && !controller.signal.aborted) {
                    restoreLastCompleteOnError(t('aiStreamInterrupted'));
                }
            } catch (err: unknown) {
                if (err instanceof DOMException && err.name === 'AbortError') {
                    return;
                }
                restoreLastCompleteOnError(t('aiImproveFailed'));
            }
        },
        [mapErrorCode, t],
    );

    const start = useCallback(
        (nextRequest: ImproveRequest) => {
            // AI-B05 + NOTES-B24: flush any pending local typing into the save queue and wait until
            // the server revision settles before starting AI generation.
            const flushed = flushDraft();
            api.settled(() => {
                const latestRevision = api.revision();
                const latestContent = flushed ?? noteRef.current.content ?? '';
                const latestHtml =
                    latestContent === (noteRef.current.content ?? '') ? noteRef.current.content_html : null;
                if (!latestContent.trim()) {
                    setOpen(true);
                    setRequest(nextRequest);
                    setSourceRevision(latestRevision);
                    setSourceContent('');
                    setSourceHtml(null);
                    setError(t('aiError_empty'));
                    return;
                }
                void runStream(nextRequest, latestRevision, latestContent, latestHtml);
            });
        },
        [api, flushDraft, runStream, t],
    );

    const regenerate = useCallback(() => {
        if (!request) return;
        start(request);
    }, [request, start]);

    const checkParticipants = useCallback(
        async (nextMode: ImproveApplyMode, nextContent: string) => {
            previewAbortRef.current?.abort();
            const controller = new AbortController();
            previewAbortRef.current = controller;
            setParticipantsChecking(true);

            try {
                const response = await fetch(`/notes/${noteRef.current.id}/ai/improvement-previews`, {
                    method: 'POST',
                    credentials: 'same-origin',
                    headers: jsonHeaders(),
                    body: JSON.stringify({ mode: nextMode, content: nextContent }),
                    signal: controller.signal,
                });
                if (!response.ok) {
                    setParticipants(null);
                    setError(mapErrorCode(await readErrorCode(response)));
                    return;
                }
                const payload = (await response.json()) as ParticipantDiff & { content_html?: string };
                setError(null);
                setParticipants({
                    added: payload.added,
                    removed: payload.removed,
                    can_change_participants: payload.can_change_participants,
                });
                if (typeof payload.content_html === 'string') {
                    setProposedHtml(payload.content_html);
                }
            } catch (err: unknown) {
                if (err instanceof DOMException && err.name === 'AbortError') return;
                setParticipants(null);
                setError(t('aiImproveFailed'));
            } finally {
                if (previewAbortRef.current === controller) {
                    setParticipantsChecking(false);
                }
            }
        },
        [mapErrorCode, t],
    );

    // Re-resolve `NOTES-B08` participants on the server whenever the user edits the proposed text.
    useEffect(() => {
        if (!open || !complete || !editedRef.current) return;
        const timer = window.setTimeout(() => {
            void checkParticipants(mode, proposed);
        }, 300);
        return () => window.clearTimeout(timer);
    }, [open, complete, mode, proposed, checkParticipants]);

    const handleProposedChange = useCallback((next: string) => {
        previewAbortRef.current?.abort();
        previewAbortRef.current = null;
        editedRef.current = true;
        setConfirmedParticipants(false);
        setProposedHtml(null);
        setParticipantsChecking(true);
        setProposed(next);
    }, []);

    const handleModeChange = useCallback((nextMode: ImproveApplyMode) => {
        if (nextMode === modeRef.current) return;
        setMode(nextMode);
        setConfirmedParticipants(false);
        if (!editedRef.current && lastCompleteRef.current) {
            setParticipants(lastCompleteRef.current.participantsByMode[nextMode]);
        } else if (editedRef.current) {
            previewAbortRef.current?.abort();
            previewAbortRef.current = null;
            setParticipantsChecking(true);
        }
    }, []);

    const stale = open && sourceRevision !== null && (draftDirty || note.revision !== sourceRevision);

    const apply = useCallback(async () => {
        if (!complete || streaming || stale || sourceRevision === null) return;
        setApplying(true);
        setError(null);
        try {
            await act('put', `/notes/${noteRef.current.id}/ai/improvements`, {
                revision: sourceRevision,
                mode,
                content: proposed,
                confirm_participant_changes: confirmedParticipants,
            });
            reset();
        } catch (err: unknown) {
            if (err instanceof SaveError) {
                const code = err.fields.revision ?? err.fields.participants ?? err.fields.content ?? err.fields.ai;
                setError(mapErrorCode(code));
            } else {
                setError(t('aiImproveFailed'));
            }
        } finally {
            setApplying(false);
        }
    }, [
        act,
        complete,
        confirmedParticipants,
        mapErrorCode,
        mode,
        proposed,
        reset,
        sourceRevision,
        stale,
        streaming,
        t,
    ]);

    return {
        open,
        request,
        sourceContent,
        sourceHtml,
        proposed,
        proposedHtml,
        streaming,
        complete,
        stale,
        error,
        applying,
        mode,
        participants,
        participantsChecking,
        confirmedParticipants,
        setConfirmedParticipants,
        start,
        regenerate,
        apply,
        discard: reset,
        onProposedChange: handleProposedChange,
        onModeChange: handleModeChange,
    };
}
