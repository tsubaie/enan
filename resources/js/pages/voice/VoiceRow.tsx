import { AlertCircle, CheckCircle2, Clock, LoaderCircle } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { CardMetadata, CardRow, CardSummary, Chip, cardFact, cardFactIcon } from '@/entity/core/Card';
import { cn } from '@/lib/cn';
import { useRelativeTime } from '@/lib/format';
import type { VoiceCaptureStatus, VoiceCaptureView } from '@/lib/voice-upload-client';

const PROCESSING_STATUSES: ReadonlySet<VoiceCaptureStatus> = new Set([
    'pending_transcription',
    'transcribing',
    'transcribed',
    'planning',
]);

export function isVoiceProcessing(status: VoiceCaptureStatus): boolean {
    return PROCESSING_STATUSES.has(status);
}

export function formatVoiceClock(totalSeconds: number): string {
    const safe = Math.max(0, Math.floor(totalSeconds));
    const minutes = Math.floor(safe / 60);
    const seconds = safe % 60;
    return `${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`;
}

const MAX_FALLBACK_HEADING_CHARS = 72;

function truncateHeading(text: string): string {
    const firstLine = text.split(/\r?\n/u)[0]?.replace(/\s+/gu, ' ').trim() ?? '';
    if (firstLine.length <= MAX_FALLBACK_HEADING_CHARS) {
        return firstLine;
    }
    // Prefer stopping at a sentence boundary near the start, otherwise on a word boundary.
    const sentenceEnd = firstLine.search(/[.!?؟。]\s/u);
    if (sentenceEnd > 12 && sentenceEnd <= MAX_FALLBACK_HEADING_CHARS) {
        return firstLine.slice(0, sentenceEnd + 1);
    }
    const clipped = firstLine.slice(0, MAX_FALLBACK_HEADING_CHARS);
    const lastSpace = clipped.lastIndexOf(' ');
    const base = lastSpace > 24 ? clipped.slice(0, lastSpace) : clipped;
    return `${base.trimEnd()}…`;
}

export function voiceCaptureHeading(capture: VoiceCaptureView, fallback: string): string {
    const proposals = capture.proposals ?? [];
    const noteCard = proposals.find((item) => item.kind === 'create_note');
    if (noteCard && typeof noteCard.payload.title === 'string' && noteCard.payload.title.trim()) {
        return noteCard.payload.title.trim();
    }
    const firstCard = proposals[0];
    if (firstCard) {
        if (typeof firstCard.payload.title === 'string' && firstCard.payload.title.trim()) {
            return firstCard.payload.title.trim();
        }
        if (firstCard.kind === 'create_kpi_reading' && typeof firstCard.payload.kpi_name === 'string') {
            const val = typeof firstCard.payload.value === 'string' ? firstCard.payload.value.trim() : '';
            return val ? `${firstCard.payload.kpi_name.trim()} · ${val}` : firstCard.payload.kpi_name.trim();
        }
        if (firstCard.kind === 'create_comment' && typeof firstCard.payload.entity_label === 'string') {
            return firstCard.payload.entity_label.trim();
        }
    }
    if (capture.transcript && capture.transcript.trim()) {
        return truncateHeading(capture.transcript);
    }
    return fallback;
}

export function voiceStatusChipClass(status: VoiceCaptureStatus): string {
    switch (status) {
        case 'ready':
        case 'partially_reviewed':
            return 'bg-accent/14 text-accent ring-accent/25';
        case 'completed':
            return 'bg-success/12 text-success ring-success/20';
        case 'failed':
            return 'bg-danger/12 text-danger ring-danger/25';
        case 'expired':
        case 'cancelled':
            return 'bg-text/[0.06] text-text-muted ring-text/[0.06]';
        default:
            return 'bg-accent/10 text-accent ring-accent/20';
    }
}

export function VoiceStatusBadge({ status, label }: { status: VoiceCaptureStatus; label: string }) {
    const processing = isVoiceProcessing(status);

    return (
        <span
            className={cn(
                'inline-flex h-6 shrink-0 items-center gap-1.5 rounded-full px-2.5 text-xs font-medium ring-1 ring-inset',
                voiceStatusChipClass(status),
            )}
        >
            {processing && <LoaderCircle className="size-3 shrink-0 animate-spin" aria-hidden />}
            {status === 'completed' && <CheckCircle2 className="size-3 shrink-0" aria-hidden />}
            {status === 'failed' && <AlertCircle className="size-3 shrink-0" aria-hidden />}
            <bdi className="truncate leading-6">{label}</bdi>
        </span>
    );
}

export function VoiceRow({ capture }: { capture: VoiceCaptureView }) {
    const t = useTranslations('voice');
    const ago = useRelativeTime();

    const modeLabel = t(`modes.${capture.mode}`);
    const title = voiceCaptureHeading(capture, modeLabel);
    const proposals = capture.proposals ?? [];
    const approved = proposals.filter((item) => item.status === 'approved').length;
    const total = proposals.length;
    const transcriptExcerpt =
        capture.transcript && capture.transcript.trim() !== title ? capture.transcript.trim() : null;

    return (
        <CardRow>
            <CardSummary title={title} description={transcriptExcerpt} />
            <CardMetadata
                progress={
                    total > 0
                        ? {
                              done: approved,
                              total,
                              label: t('inbox.proposalProgress', { done: approved, total }),
                          }
                        : undefined
                }
                state={
                    <>
                        <VoiceStatusBadge
                            status={capture.status}
                            label={t(`inbox.status.${capture.status}` as never)}
                        />
                        <Chip className="max-sm:hidden">{modeLabel}</Chip>
                    </>
                }
            >
                <span className={cn(cardFact, 'tabular-nums')}>
                    <Clock className={cardFactIcon} aria-hidden />
                    {capture.duration_seconds > 0 && (
                        <>
                            <span>{formatVoiceClock(capture.duration_seconds)}</span>
                            <span aria-hidden className="opacity-50">
                                ·
                            </span>
                        </>
                    )}
                    <time dateTime={capture.created_at ?? capture.captured_at}>
                        {ago(capture.created_at ?? capture.captured_at)}
                    </time>
                </span>
            </CardMetadata>
        </CardRow>
    );
}
