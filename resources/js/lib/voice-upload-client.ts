import type { ProposalCard } from '@/components/ai/ProposalReviewPanel';

import { sha256Hex, sliceBlobIntoChunks, type VoiceCaptureMode, type VoiceDraft } from './voice-drafts';
import { readXsrfToken } from './xsrf';

export type VoiceUploadLimits = {
    max_bytes: number;
    client_stop_bytes: number;
    max_duration_seconds: number;
    client_stop_duration_seconds: number;
    chunk_seconds: number;
    accepted_mimes: string[];
    speech_configured: boolean;
    destination_label: string | null;
    destination_local: boolean;
};

export type VoiceUploadState = {
    upload_id: string;
    status: 'open' | 'committed' | 'abandoned' | 'expired';
    received_sequences: number[];
    total_bytes: number;
    capture_id: string | null;
    expires_at: string;
};

export type TranscriptSegment = {
    speaker: string | null;
    start_seconds: number;
    end_seconds: number;
    text: string;
};

export type VoiceCaptureStatus =
    | 'pending_transcription'
    | 'transcribing'
    | 'transcribed'
    | 'planning'
    | 'ready'
    | 'partially_reviewed'
    | 'completed'
    | 'failed'
    | 'cancelled'
    | 'expired';

export type VoiceCaptureView = {
    id: string;
    mode: VoiceCaptureMode;
    target_type?: 'note' | 'committee' | null;
    target_id?: string | null;
    target_label?: string | null;
    status: VoiceCaptureStatus;
    duration_seconds: number;
    captured_at: string;
    captured_at_uncertain: boolean;
    has_audio: boolean;
    transcript: string | null;
    segments: TranscriptSegment[];
    error_code: string | null;
    transcribed_at: string | null;
    audio_expires_at: string | null;
    transcript_expires_at: string | null;
    review_completed_at?: string | null;
    created_at?: string;
    proposals?: ProposalCard[];
};

export type CommitOutcome = {
    committed: Array<{
        proposal_id: string;
        kind: string;
        entity_type: string;
        entity_id: string;
    }>;
    note_revisions: Record<string, number>;
};

export class VoiceApiError extends Error {
    readonly status: number;
    readonly code: string;

    constructor(status: number, code: string, message?: string) {
        super(message ?? code);
        this.status = status;
        this.code = code;
    }
}

function baseHeaders(contentType?: string): Record<string, string> {
    const headers: Record<string, string> = { Accept: 'application/json' };
    if (contentType) {
        headers['Content-Type'] = contentType;
    }
    const token = readXsrfToken();
    if (token) {
        headers['X-XSRF-TOKEN'] = token;
    }
    return headers;
}

async function extractErrorCode(response: Response): Promise<string> {
    try {
        const body = (await response.json()) as {
            errors?: Record<string, string | string[]>;
            message?: string;
        };
        const first = Object.values(body.errors ?? {})[0];
        if (Array.isArray(first) && first[0]) {
            return first[0];
        }
        if (typeof first === 'string' && first) {
            return first;
        }
        if (body.message) {
            return body.message;
        }
    } catch {
        // Non-JSON response body.
    }
    if (response.status === 409) {
        return 'chunk_conflict';
    }
    if (response.status === 413) {
        return 'max_size';
    }
    if (response.status === 429) {
        return 'rate_limited';
    }
    return 'upload_failed';
}

export async function fetchVoiceLimits(signal?: AbortSignal): Promise<VoiceUploadLimits> {
    const response = await fetch('/api/v1/voice-uploads/limits', {
        method: 'GET',
        headers: baseHeaders(),
        credentials: 'same-origin',
        signal,
    });
    if (!response.ok) {
        throw new VoiceApiError(response.status, await extractErrorCode(response));
    }
    return (await response.json()) as VoiceUploadLimits;
}

export async function openOrResumeVoiceUpload(draft: VoiceDraft, signal?: AbortSignal): Promise<VoiceUploadState> {
    if (draft.uploadId) {
        const statusRes = await fetch(`/api/v1/voice-uploads/${draft.uploadId}`, {
            method: 'GET',
            headers: baseHeaders(),
            credentials: 'same-origin',
            signal,
        });
        if (statusRes.ok) {
            const state = (await statusRes.json()) as VoiceUploadState;
            if (state.status === 'open' || state.status === 'committed') {
                return state;
            }
        }
    }

    const response = await fetch('/api/v1/voice-uploads', {
        method: 'POST',
        headers: baseHeaders('application/json'),
        credentials: 'same-origin',
        signal,
        body: JSON.stringify({
            idempotency_key: draft.id,
            mode: draft.mode,
            declared_mime: draft.mimeType || 'audio/webm',
            filename: draft.filename,
            expected_bytes: draft.blob.size,
            duration_seconds: Math.round(draft.durationSeconds),
            captured_at: draft.capturedAt,
            captured_at_uncertain: draft.capturedAtUncertain,
            diarize: draft.diarize,
            target_type: draft.target?.type ?? null,
            target_id: draft.target?.id ?? null,
        }),
    });

    if (!response.ok) {
        throw new VoiceApiError(response.status, await extractErrorCode(response));
    }

    return (await response.json()) as VoiceUploadState;
}

export async function uploadVoiceDraft(
    draft: VoiceDraft,
    options: {
        onUploadId?: (uploadId: string) => void;
        onProgress?: (uploadedChunks: number, totalChunks: number) => void;
        signal?: AbortSignal;
    } = {},
): Promise<VoiceCaptureView> {
    const chunks = sliceBlobIntoChunks(draft.blob);
    if (chunks.length === 0) {
        throw new VoiceApiError(422, 'empty');
    }

    const session = await openOrResumeVoiceUpload(draft, options.signal);
    options.onUploadId?.(session.upload_id);

    // If a previous attempt already committed this upload, fetch the committed capture directly.
    if (session.status === 'committed' && session.capture_id) {
        options.onProgress?.(chunks.length, chunks.length);
        return fetchVoiceCapture(session.capture_id, options.signal);
    }

    const received = new Set(session.received_sequences);
    let completed = received.size;
    options.onProgress?.(completed, chunks.length);

    for (let seq = 0; seq < chunks.length; seq += 1) {
        if (received.has(seq)) {
            continue;
        }
        const chunk = chunks[seq];
        const chunkSha = await sha256Hex(chunk);
        const putRes = await fetch(`/api/v1/voice-uploads/${session.upload_id}/chunks/${seq}`, {
            method: 'PUT',
            headers: {
                ...baseHeaders('application/octet-stream'),
                'X-Chunk-Sha256': chunkSha,
            },
            credentials: 'same-origin',
            signal: options.signal,
            body: await chunk.arrayBuffer(),
        });

        if (!putRes.ok) {
            throw new VoiceApiError(putRes.status, await extractErrorCode(putRes));
        }

        completed += 1;
        options.onProgress?.(completed, chunks.length);
    }

    const wholeSha = await sha256Hex(draft.blob);
    const commitRes = await fetch(`/api/v1/voice-uploads/${session.upload_id}/commit`, {
        method: 'POST',
        headers: baseHeaders('application/json'),
        credentials: 'same-origin',
        signal: options.signal,
        body: JSON.stringify({
            expected_chunks: chunks.length,
            sha256: wholeSha,
            duration_seconds: Math.round(draft.durationSeconds),
            captured_at: draft.capturedAt,
            captured_at_uncertain: draft.capturedAtUncertain,
        }),
    });

    if (!commitRes.ok) {
        throw new VoiceApiError(commitRes.status, await extractErrorCode(commitRes));
    }

    return (await commitRes.json()) as VoiceCaptureView;
}

export async function abandonVoiceUpload(uploadId: string): Promise<void> {
    await fetch(`/api/v1/voice-uploads/${uploadId}`, {
        method: 'DELETE',
        headers: baseHeaders(),
        credentials: 'same-origin',
    });
}

export async function fetchVoiceCapture(captureId: string, signal?: AbortSignal): Promise<VoiceCaptureView> {
    const response = await fetch(`/voice/captures/${captureId}`, {
        method: 'GET',
        headers: baseHeaders(),
        credentials: 'same-origin',
        signal,
    });
    if (!response.ok) {
        throw new VoiceApiError(response.status, await extractErrorCode(response));
    }
    return (await response.json()) as VoiceCaptureView;
}

export async function retryVoiceCapture(
    captureId: string,
    confirmDestinationChange = false,
): Promise<VoiceCaptureView> {
    const response = await fetch(`/voice/captures/${captureId}/retry`, {
        method: 'POST',
        headers: baseHeaders('application/json'),
        credentials: 'same-origin',
        body: JSON.stringify({
            confirm_destination_change: confirmDestinationChange,
        }),
    });
    if (!response.ok) {
        throw new VoiceApiError(response.status, await extractErrorCode(response));
    }
    return (await response.json()) as VoiceCaptureView;
}

export async function redraftVoiceCapture(
    captureId: string,
    input: {
        transcript?: string;
        mode?: VoiceCaptureMode;
        confirmDestinationChange?: boolean;
    } = {},
): Promise<VoiceCaptureView> {
    const response = await fetch(`/voice/captures/${captureId}/plans`, {
        method: 'POST',
        headers: baseHeaders('application/json'),
        credentials: 'same-origin',
        body: JSON.stringify({
            transcript: input.transcript,
            mode: input.mode,
            confirm_destination_change: input.confirmDestinationChange ?? false,
        }),
    });
    if (!response.ok) {
        throw new VoiceApiError(response.status, await extractErrorCode(response));
    }
    return (await response.json()) as VoiceCaptureView;
}

export async function deleteVoiceCapture(captureId: string, options: { keepalive?: boolean } = {}): Promise<void> {
    const response = await fetch(`/voice/captures/${captureId}`, {
        method: 'DELETE',
        headers: baseHeaders(),
        credentials: 'same-origin',
        keepalive: options.keepalive,
    });
    if (!response.ok) {
        throw new VoiceApiError(response.status, await extractErrorCode(response));
    }
}

export async function commitVoiceProposals(
    runId: string,
    items: Array<{ id: string; payload?: Record<string, unknown> }>,
    unlinkOrphanedChildren = false,
): Promise<CommitOutcome> {
    const response = await fetch('/ai/proposals/commits', {
        method: 'POST',
        headers: baseHeaders('application/json'),
        credentials: 'same-origin',
        body: JSON.stringify({
            run_id: runId,
            items,
            unlink_orphaned_children: unlinkOrphanedChildren,
        }),
    });
    if (!response.ok) {
        throw new VoiceApiError(response.status, await extractErrorCode(response));
    }
    return (await response.json()) as CommitOutcome;
}

export async function dismissVoiceProposal(proposalId: string): Promise<void> {
    const response = await fetch(`/ai/proposals/${proposalId}`, {
        method: 'DELETE',
        headers: baseHeaders(),
        credentials: 'same-origin',
    });
    if (!response.ok) {
        throw new VoiceApiError(response.status, await extractErrorCode(response));
    }
}
