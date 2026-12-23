import {
    AlertCircle,
    Check,
    Copy,
    Download,
    FileAudio,
    LoaderCircle,
    Mic,
    Pause,
    Play,
    RotateCcw,
    Trash2,
    Upload,
} from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState, type ChangeEvent } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Checkbox } from '@/components/Checkbox';
import { DatePicker } from '@/components/DatePicker';
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/Dialog';
import { Segmented } from '@/components/Segmented';
import {
    createDraftId,
    deleteVoiceDraft,
    downloadVoiceDraft,
    listVoiceDrafts,
    saveVoiceDraft,
    type VoiceCaptureMode,
    type VoiceDraft,
} from '@/lib/voice-drafts';
import {
    abandonVoiceUpload,
    fetchVoiceCapture,
    fetchVoiceLimits,
    retryVoiceCapture,
    uploadVoiceDraft,
    VoiceApiError,
    type VoiceCaptureView,
    type VoiceUploadLimits,
} from '@/lib/voice-upload-client';

import { RadialVoiceMeter } from './RadialVoiceMeter';
import { WaveformStrip } from './WaveformStrip';

const DEFAULT_MAX_BYTES = 25 * 1024 * 1024;
const DEFAULT_STOP_BYTES = 24 * 1024 * 1024;
const DEFAULT_STOP_SECONDS = 899;
const RECORDING_TIMESLICE_MS = 250;
const MIC_UNMUTE_TIMEOUT_MS = 1200;
const RECORDING_BITRATE = 64_000;
const POLL_INTERVAL_MS = 2000;
const METER_BAR_COUNT = 48;
const EMPTY_LEVELS: number[] = Array.from({ length: METER_BAR_COUNT }, () => 0);

const MODES: VoiceCaptureMode[] = ['auto', 'task', 'note', 'meeting', 'transcript'];

type WakeLockSentinelLike = { release: () => Promise<void> };

type SheetPhase =
    | 'idle'
    | 'starting'
    | 'recording'
    | 'paused'
    | 'draft_review'
    | 'uploading'
    | 'transcribing'
    | 'result';

export type VoiceCaptureSheetProps = {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    userKey: string | null;
    onNotice?: (message: string) => void;
};

function pickRecordingMime(): { mimeType: string; extension: string } {
    if (typeof MediaRecorder === 'undefined' || typeof MediaRecorder.isTypeSupported !== 'function') {
        return { mimeType: 'audio/webm', extension: 'webm' };
    }
    const candidates: Array<{ mimeType: string; extension: string }> = [
        { mimeType: 'audio/webm;codecs=opus', extension: 'webm' },
        { mimeType: 'audio/webm', extension: 'webm' },
        { mimeType: 'audio/mp4', extension: 'm4a' },
        { mimeType: 'audio/ogg;codecs=opus', extension: 'ogg' },
    ];
    for (const candidate of candidates) {
        if (MediaRecorder.isTypeSupported(candidate.mimeType)) {
            return candidate;
        }
    }
    return { mimeType: 'audio/webm', extension: 'webm' };
}

function formatClock(totalSeconds: number): string {
    const safe = Math.max(0, Math.floor(totalSeconds));
    const minutes = Math.floor(safe / 60);
    const seconds = safe % 60;
    return `${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`;
}

function formatMegabytes(bytes: number): string {
    const mb = bytes / (1024 * 1024);
    return mb < 0.1 ? `${Math.max(1, Math.round(bytes / 1024))} KB` : `${mb.toFixed(1)} MB`;
}

function toLocalDateInput(iso: string): string {
    const parsed = new Date(iso);
    if (Number.isNaN(parsed.getTime())) {
        return new Date().toISOString().slice(0, 10);
    }
    const year = parsed.getFullYear();
    const month = String(parsed.getMonth() + 1).padStart(2, '0');
    const day = String(parsed.getDate()).padStart(2, '0');
    return `${year}-${month}-${day}`;
}

function dateInputToIso(dateValue: string, fallbackIso: string): string {
    if (!/^\d{4}-\d{2}-\d{2}$/u.test(dateValue)) {
        return fallbackIso;
    }
    const [year, month, day] = dateValue.split('-').map(Number);
    const base = new Date(fallbackIso);
    const hours = Number.isNaN(base.getTime()) ? 12 : base.getHours();
    const minutes = Number.isNaN(base.getTime()) ? 0 : base.getMinutes();
    return new Date(year, month - 1, day, hours, minutes, 0).toISOString();
}

export function VoiceCaptureSheet({ open, onOpenChange, userKey, onNotice }: VoiceCaptureSheetProps) {
    const t = useTranslations('voice');
    const common = useTranslations('common');

    const [phase, setPhase] = useState<SheetPhase>('idle');
    const [mode, setMode] = useState<VoiceCaptureMode>('auto');
    const [diarize, setDiarize] = useState(false);
    const [limits, setLimits] = useState<VoiceUploadLimits | null>(null);
    const [recoveredDrafts, setRecoveredDrafts] = useState<VoiceDraft[]>([]);
    const [activeDraft, setActiveDraft] = useState<VoiceDraft | null>(null);
    const [capture, setCapture] = useState<VoiceCaptureView | null>(null);
    const [elapsedSeconds, setElapsedSeconds] = useState(0);
    const [recordedBytes, setRecordedBytes] = useState(0);
    const [uploadProgress, setUploadProgress] = useState<{ done: number; total: number }>({ done: 0, total: 0 });
    const [errorCode, setErrorCode] = useState<string | null>(null);
    const [needsDestinationConfirm, setNeedsDestinationConfirm] = useState(false);
    const [copied, setCopied] = useState(false);
    const [autoPausedNotice, setAutoPausedNotice] = useState(false);
    const [dateConfirmed, setDateConfirmed] = useState(true);
    const [importDateValue, setImportDateValue] = useState('');
    const [audioLevels, setAudioLevels] = useState<number[]>(EMPTY_LEVELS);
    const [waveformPeaks, setWaveformPeaks] = useState<number[]>([]);
    const [confirmDiscard, setConfirmDiscard] = useState(false);
    const [previewUrl, setPreviewUrl] = useState<string | null>(null);
    const [previewPlaying, setPreviewPlaying] = useState(false);
    const [previewProgress, setPreviewProgress] = useState(0);
    const [previewCurrentSec, setPreviewCurrentSec] = useState(0);
    const [previewDurationSec, setPreviewDurationSec] = useState(0);
    const [playbackSecond, setPlaybackSecond] = useState<number | null>(null);

    const fileInputRef = useRef<HTMLInputElement | null>(null);
    const mountedRef = useRef(true);
    const previewAudioRef = useRef<HTMLAudioElement | null>(null);
    const resultAudioRef = useRef<HTMLAudioElement | null>(null);
    const mediaRecorderRef = useRef<MediaRecorder | null>(null);
    const mediaStreamRef = useRef<MediaStream | null>(null);
    const audioContextRef = useRef<AudioContext | null>(null);
    const analyserRef = useRef<AnalyserNode | null>(null);
    const meterRafRef = useRef<number | null>(null);
    const lastPeakPushRef = useRef(0);
    const chunksRef = useRef<Blob[]>([]);
    const bytesRef = useRef(0);
    const secondsRef = useRef(0);
    const timerRef = useRef<number | null>(null);
    const wakeLockRef = useRef<WakeLockSentinelLike | null>(null);
    const uploadAbortRef = useRef<AbortController | null>(null);
    const recordingMetaRef = useRef<{ mimeType: string; extension: string; startedAt: string }>({
        mimeType: 'audio/webm',
        extension: 'webm',
        startedAt: new Date().toISOString(),
    });

    const maxBytes = limits?.max_bytes ?? DEFAULT_MAX_BYTES;
    const stopBytes = limits?.client_stop_bytes ?? DEFAULT_STOP_BYTES;
    const stopSeconds = limits?.client_stop_duration_seconds ?? DEFAULT_STOP_SECONDS;
    const todayLocal = useMemo(() => toLocalDateInput(new Date().toISOString()), []);
    const modeOptions = useMemo(
        () => MODES.map((candidate) => ({ value: candidate, label: t(`modes.${candidate}`) })),
        [t],
    );

    const releaseWakeLock = useCallback(() => {
        const sentinel = wakeLockRef.current;
        wakeLockRef.current = null;
        if (sentinel) {
            void sentinel.release().catch(() => undefined);
        }
    }, []);

    const stopTimer = useCallback(() => {
        if (timerRef.current !== null) {
            window.clearInterval(timerRef.current);
            timerRef.current = null;
        }
    }, []);

    const stopAudioMeter = useCallback((closeContext: boolean) => {
        if (meterRafRef.current !== null) {
            window.cancelAnimationFrame(meterRafRef.current);
            meterRafRef.current = null;
        }
        setAudioLevels(EMPTY_LEVELS);
        if (closeContext) {
            analyserRef.current = null;
            const ctx = audioContextRef.current;
            audioContextRef.current = null;
            if (ctx) {
                void ctx.close().catch(() => undefined);
            }
        }
    }, []);

    const startAudioMeterLoop = useCallback(() => {
        const analyser = analyserRef.current;
        if (!analyser) {
            return;
        }
        const bins = new Uint8Array(analyser.frequencyBinCount);
        const reducedMotion =
            typeof window !== 'undefined' &&
            typeof window.matchMedia === 'function' &&
            window.matchMedia('(prefers-reduced-motion: reduce)').matches;
        let lastFrame = 0;
        const minIntervalMs = reducedMotion ? 160 : 40;

        const tick = (now: number) => {
            if (now - lastFrame >= minIntervalMs) {
                lastFrame = now;
                analyser.getByteFrequencyData(bins);
                // Map the speech-rich lower/mid frequency bins evenly around the ring.
                const usableBins = Math.max(1, Math.floor(bins.length * 0.72));
                const next = Array.from({ length: METER_BAR_COUNT }, (_, i) => {
                    const binIndex = Math.floor((i * 7) % usableBins);
                    const raw = bins[binIndex] / 255;
                    // Keep quiet room noise calm while speech spikes clearly.
                    return raw < 0.08 ? 0 : Math.min(1, Math.pow(raw, 1.35) * 1.25);
                });
                setAudioLevels(next);

                // Push one scrolling history bar every ~180ms so the user sees persistent speech capture.
                if (now - lastPeakPushRef.current >= 180) {
                    lastPeakPushRef.current = now;
                    let peak = 0;
                    for (let i = 0; i < next.length; i += 1) {
                        if (next[i] > peak) {
                            peak = next[i];
                        }
                    }
                    setWaveformPeaks((prev) => (prev.length >= 96 ? [...prev.slice(-95), peak] : [...prev, peak]));
                }
            }
            meterRafRef.current = window.requestAnimationFrame(tick);
        };

        if (meterRafRef.current !== null) {
            window.cancelAnimationFrame(meterRafRef.current);
        }
        meterRafRef.current = window.requestAnimationFrame(tick);
    }, []);

    const attachAudioMeter = useCallback(async (stream: MediaStream) => {
        const AudioCtx =
            typeof window !== 'undefined'
                ? window.AudioContext ||
                  (window as Window & { webkitAudioContext?: typeof AudioContext }).webkitAudioContext
                : undefined;
        if (!AudioCtx) {
            return;
        }
        try {
            const ctx = new AudioCtx();
            if (ctx.state === 'suspended') {
                await ctx.resume();
            }
            const source = ctx.createMediaStreamSource(stream);
            const analyser = ctx.createAnalyser();
            analyser.fftSize = 128;
            analyser.smoothingTimeConstant = 0.72;
            source.connect(analyser);
            audioContextRef.current = ctx;
            analyserRef.current = analyser;
        } catch {
            // Best-effort live meter; recording works normally even if Web Audio is blocked.
        }
    }, []);

    const stopMediaTracks = useCallback(() => {
        stopAudioMeter(true);
        if (mediaStreamRef.current) {
            for (const track of mediaStreamRef.current.getTracks()) {
                track.stop();
            }
            mediaStreamRef.current = null;
        }
        mediaRecorderRef.current = null;
    }, [stopAudioMeter]);

    const refreshDrafts = useCallback(async () => {
        if (!userKey) {
            setRecoveredDrafts([]);
            return;
        }
        const drafts = await listVoiceDrafts(userKey);
        setRecoveredDrafts(drafts);
    }, [userKey]);

    // Load server limits and account-scoped local drafts whenever the sheet opens.
    useEffect(() => {
        if (!open) {
            return;
        }
        const controller = new AbortController();
        void refreshDrafts();
        void fetchVoiceLimits(controller.signal)
            .then((data) => setLimits(data))
            .catch(() => undefined);
        return () => controller.abort();
    }, [open, refreshDrafts]);

    // Clear state if the authenticated user changes.
    useEffect(() => {
        setRecoveredDrafts([]);
        setActiveDraft(null);
        setCapture(null);
        setErrorCode(null);
        setConfirmDiscard(false);
        setPhase('idle');
    }, [userKey]);

    // Manage object URL lifecycle for local draft playback preview.
    useEffect(() => {
        if (phase !== 'draft_review' || !activeDraft) {
            setPreviewUrl(null);
            setPreviewPlaying(false);
            setPreviewProgress(0);
            setPreviewCurrentSec(0);
            setPreviewDurationSec(0);
            return;
        }
        if (typeof URL === 'undefined' || typeof URL.createObjectURL !== 'function') {
            return;
        }
        let url: string;
        try {
            url = URL.createObjectURL(activeDraft.blob);
        } catch {
            setPreviewUrl(null);
            return;
        }
        setPreviewUrl(url);
        setPreviewPlaying(false);
        setPreviewProgress(0);
        setPreviewCurrentSec(0);
        setPreviewDurationSec(activeDraft.durationSeconds);

        return () => {
            URL.revokeObjectURL(url);
        };
    }, [phase, activeDraft]);

    // Auto-pause active recording if the tab is backgrounded (VOICE-B01 mobile resilience).
    useEffect(() => {
        if (phase !== 'recording') {
            return;
        }
        const handleVisibility = () => {
            if (document.visibilityState === 'hidden') {
                const recorder = mediaRecorderRef.current;
                if (recorder && recorder.state === 'recording' && typeof recorder.pause === 'function') {
                    recorder.pause();
                    stopTimer();
                    stopAudioMeter(false);
                    releaseWakeLock();
                    setPhase('paused');
                    setAutoPausedNotice(true);
                }
            }
        };
        document.addEventListener('visibilitychange', handleVisibility);
        return () => document.removeEventListener('visibilitychange', handleVisibility);
    }, [phase, stopTimer, stopAudioMeter, releaseWakeLock]);

    // Poll capture transcription status until terminal state.
    useEffect(() => {
        if (phase !== 'transcribing' || !capture) {
            return;
        }
        if (capture.status !== 'pending_transcription' && capture.status !== 'transcribing') {
            setPhase('result');
            return;
        }
        let cancelled = false;
        const timer = window.setInterval(() => {
            void fetchVoiceCapture(capture.id)
                .then((next) => {
                    if (cancelled) {
                        return;
                    }
                    setCapture(next);
                    if (next.status !== 'pending_transcription' && next.status !== 'transcribing') {
                        setPhase('result');
                    }
                })
                .catch(() => undefined);
        }, POLL_INTERVAL_MS);

        return () => {
            cancelled = true;
            window.clearInterval(timer);
        };
    }, [phase, capture]);

    // Clean up active recording resources on unmount.
    useEffect(() => {
        mountedRef.current = true;
        return () => {
            mountedRef.current = false;
            stopTimer();
            releaseWakeLock();
            stopMediaTracks();
            uploadAbortRef.current?.abort();
        };
    }, [stopTimer, releaseWakeLock, stopMediaTracks]);

    const beginUpload = useCallback(
        async (draft: VoiceDraft) => {
            setErrorCode(null);
            setNeedsDestinationConfirm(false);
            setActiveDraft(draft);
            setPhase('uploading');
            setUploadProgress({ done: 0, total: 1 });

            const controller = new AbortController();
            uploadAbortRef.current = controller;

            try {
                const committed = await uploadVoiceDraft(draft, {
                    signal: controller.signal,
                    onUploadId: (uploadId) => {
                        const updated: VoiceDraft = { ...draft, uploadId, updatedAt: Date.now() };
                        setActiveDraft(updated);
                        void saveVoiceDraft(updated);
                    },
                    onProgress: (done, total) => setUploadProgress({ done, total }),
                });

                // VOICE-B01: remove local draft immediately after verified commit.
                await deleteVoiceDraft(draft.id);
                await refreshDrafts();
                setActiveDraft(null);
                setCapture(committed);
                setPhase(
                    committed.status === 'pending_transcription' || committed.status === 'transcribing'
                        ? 'transcribing'
                        : 'result',
                );
            } catch (error) {
                if (controller.signal.aborted) {
                    setPhase('draft_review');
                    return;
                }
                const code = error instanceof VoiceApiError ? error.code : 'upload_failed';
                setErrorCode(code);
                setPhase('draft_review');
            } finally {
                if (uploadAbortRef.current === controller) {
                    uploadAbortRef.current = null;
                }
            }
        },
        [refreshDrafts],
    );

    const finalizeRecording = useCallback(async () => {
        stopTimer();
        releaseWakeLock();
        stopMediaTracks();

        const blob = new Blob(chunksRef.current, { type: recordingMetaRef.current.mimeType });
        chunksRef.current = [];

        if (blob.size === 0 || !userKey) {
            setPhase('idle');
            return;
        }

        const now = Date.now();
        const draft: VoiceDraft = {
            id: createDraftId(),
            userKey,
            blob,
            mimeType: recordingMetaRef.current.mimeType,
            filename: `enan-voice-${new Date(now).toISOString().slice(0, 19).replace(/[:T]/g, '-')}.${recordingMetaRef.current.extension}`,
            durationSeconds: Math.max(1, secondsRef.current),
            capturedAt: recordingMetaRef.current.startedAt,
            capturedAtUncertain: false,
            mode,
            diarize,
            createdAt: now,
            updatedAt: now,
        };

        await saveVoiceDraft(draft);
        await refreshDrafts();
        setActiveDraft(draft);
        setDateConfirmed(true);
        setImportDateValue(toLocalDateInput(draft.capturedAt));
        setPhase('draft_review');
    }, [diarize, mode, refreshDrafts, releaseWakeLock, stopMediaTracks, stopTimer, userKey]);

    const stopRecording = useCallback(() => {
        const recorder = mediaRecorderRef.current;
        if (!recorder) {
            return;
        }
        if (recorder.state === 'recording' || recorder.state === 'paused') {
            recorder.stop();
        }
    }, []);

    const startTimer = useCallback(() => {
        stopTimer();
        timerRef.current = window.setInterval(() => {
            secondsRef.current += 1;
            setElapsedSeconds(secondsRef.current);
            if (secondsRef.current >= stopSeconds) {
                stopRecording();
            }
        }, 1000);
    }, [stopRecording, stopSeconds, stopTimer]);

    const requestWakeLock = useCallback(async () => {
        const nav = navigator as Navigator & {
            wakeLock?: { request: (type: 'screen') => Promise<WakeLockSentinelLike> };
        };
        if (!nav.wakeLock) {
            return;
        }
        try {
            wakeLockRef.current = await nav.wakeLock.request('screen');
        } catch {
            // Wake lock is best-effort on browsers that support it.
        }
    }, []);

    // VOICE-B01: recording starts strictly from an explicit user click gesture.
    const handleStartRecording = async () => {
        setErrorCode(null);
        setAutoPausedNotice(false);
        setCapture(null);

        if (
            typeof navigator === 'undefined' ||
            !navigator.mediaDevices ||
            typeof navigator.mediaDevices.getUserMedia !== 'function' ||
            typeof MediaRecorder === 'undefined'
        ) {
            setErrorCode('microphone_unsupported');
            return;
        }

        setPhase('starting');

        try {
            const stream = await navigator.mediaDevices.getUserMedia({
                audio: {
                    echoCancellation: true,
                    noiseSuppression: true,
                    autoGainControl: true,
                },
            });

            // Wait for hardware mic / Bluetooth profile switch so the first 2-3s of speech are never clipped.
            const audioTrack = stream.getAudioTracks()[0];
            if (audioTrack && audioTrack.muted) {
                await new Promise<void>((resolve) => {
                    const timer = window.setTimeout(resolve, MIC_UNMUTE_TIMEOUT_MS);
                    audioTrack.addEventListener(
                        'unmute',
                        () => {
                            window.clearTimeout(timer);
                            resolve();
                        },
                        { once: true },
                    );
                });
            }

            if (!mountedRef.current) {
                for (const track of stream.getTracks()) {
                    track.stop();
                }
                return;
            }

            // Attach & resume Web Audio BEFORE MediaRecorder starts so PipeWire/CoreAudio doesn't re-negotiate mid-start.
            await attachAudioMeter(stream);

            const chosen = pickRecordingMime();
            const recorder = new MediaRecorder(stream, {
                mimeType: chosen.mimeType,
                audioBitsPerSecond: RECORDING_BITRATE,
            });

            mediaStreamRef.current = stream;
            mediaRecorderRef.current = recorder;
            chunksRef.current = [];
            bytesRef.current = 0;
            secondsRef.current = 0;

            recorder.ondataavailable = (event: BlobEvent) => {
                if (event.data && event.data.size > 0) {
                    chunksRef.current.push(event.data);
                    bytesRef.current += event.data.size;
                    setRecordedBytes(bytesRef.current);
                    if (bytesRef.current >= stopBytes) {
                        stopRecording();
                    }
                }
            };

            recorder.onstart = () => {
                recordingMetaRef.current = {
                    mimeType: chosen.mimeType,
                    extension: chosen.extension,
                    startedAt: new Date().toISOString(),
                };
                setElapsedSeconds(0);
                setRecordedBytes(0);
                setWaveformPeaks([]);
                setConfirmDiscard(false);
                lastPeakPushRef.current = 0;
                setPhase('recording');
                startTimer();
                startAudioMeterLoop();
                void requestWakeLock();
            };

            recorder.onstop = () => {
                void finalizeRecording();
            };

            recorder.start(RECORDING_TIMESLICE_MS);
        } catch (error) {
            stopMediaTracks();
            setPhase('idle');
            const name = error instanceof Error ? error.name : '';
            setErrorCode(
                name === 'NotAllowedError' || name === 'PermissionDeniedError'
                    ? 'microphone_denied'
                    : 'microphone_failed',
            );
        }
    };

    const handlePauseRecording = () => {
        const recorder = mediaRecorderRef.current;
        if (recorder && recorder.state === 'recording' && typeof recorder.pause === 'function') {
            recorder.pause();
            stopTimer();
            stopAudioMeter(false);
            releaseWakeLock();
            setPhase('paused');
        }
    };

    const handleResumeRecording = () => {
        const recorder = mediaRecorderRef.current;
        if (recorder && recorder.state === 'paused' && typeof recorder.resume === 'function') {
            recorder.resume();
            setAutoPausedNotice(false);
            setPhase('recording');
            startTimer();
            startAudioMeterLoop();
            void requestWakeLock();
        }
    };

    const handleCancelRecording = () => {
        if (secondsRef.current >= 2 && !confirmDiscard) {
            setConfirmDiscard(true);
            return;
        }
        const recorder = mediaRecorderRef.current;
        if (recorder) {
            recorder.onstop = null;
            if (recorder.state === 'recording' || recorder.state === 'paused') {
                recorder.stop();
            }
        }
        chunksRef.current = [];
        stopTimer();
        releaseWakeLock();
        stopMediaTracks();
        setElapsedSeconds(0);
        setRecordedBytes(0);
        setWaveformPeaks([]);
        setConfirmDiscard(false);
        setAutoPausedNotice(false);
        setPhase('idle');
    };

    const handleImportFile = async (event: ChangeEvent<HTMLInputElement>) => {
        const file = event.target.files?.[0];
        event.target.value = '';
        if (!file || !userKey) {
            return;
        }
        setErrorCode(null);

        if (file.size === 0) {
            setErrorCode('empty');
            return;
        }
        if (file.size > maxBytes) {
            setErrorCode('max_size');
            return;
        }

        const now = Date.now();
        const inferredDate =
            file.lastModified && file.lastModified > 0
                ? new Date(file.lastModified).toISOString()
                : new Date(now).toISOString();

        const draft: VoiceDraft = {
            id: createDraftId(),
            userKey,
            blob: file,
            mimeType: file.type || 'audio/mp4',
            filename: file.name || 'imported-audio.m4a',
            durationSeconds: 0,
            capturedAt: inferredDate,
            capturedAtUncertain: true,
            mode,
            diarize,
            createdAt: now,
            updatedAt: now,
        };

        await saveVoiceDraft(draft);
        await refreshDrafts();
        setWaveformPeaks([]);
        setActiveDraft(draft);
        setImportDateValue(toLocalDateInput(inferredDate));
        setDateConfirmed(false);
        setPhase('draft_review');
    };

    const handleTogglePreview = () => {
        const audio = previewAudioRef.current;
        if (!audio) {
            return;
        }
        if (audio.paused) {
            void audio.play().catch(() => undefined);
        } else {
            audio.pause();
        }
    };

    const handleSeekPreview = (ratio: number) => {
        const audio = previewAudioRef.current;
        if (!audio) {
            return;
        }
        const total =
            Number.isFinite(audio.duration) && audio.duration > 0
                ? audio.duration
                : previewDurationSec || activeDraft?.durationSeconds || 0;
        if (total > 0) {
            audio.currentTime = ratio * total;
            setPreviewCurrentSec(audio.currentTime);
            setPreviewProgress(ratio);
        }
    };

    const handleSeekResultSegment = (seconds: number) => {
        const audio = resultAudioRef.current;
        if (!audio) {
            return;
        }
        audio.currentTime = Math.max(0, seconds);
        setPlaybackSecond(seconds);
        void audio.play().catch(() => undefined);
    };

    const handleDiscardDraft = async (draft: VoiceDraft) => {
        if (draft.uploadId) {
            void abandonVoiceUpload(draft.uploadId).catch(() => undefined);
        }
        await deleteVoiceDraft(draft.id);
        await refreshDrafts();
        if (activeDraft?.id === draft.id) {
            setActiveDraft(null);
            setErrorCode(null);
            setPhase('idle');
        }
    };

    const handleUploadDraftClick = async (draft: VoiceDraft) => {
        const updated: VoiceDraft = {
            ...draft,
            capturedAt:
                draft.capturedAtUncertain && importDateValue
                    ? dateInputToIso(importDateValue, draft.capturedAt)
                    : draft.capturedAt,
            capturedAtUncertain: draft.capturedAtUncertain && !dateConfirmed,
            updatedAt: Date.now(),
        };
        await saveVoiceDraft(updated);
        await beginUpload(updated);
    };

    const handleRetryTranscription = async (confirmDestination = false) => {
        if (!capture) {
            return;
        }
        setErrorCode(null);
        setNeedsDestinationConfirm(false);
        try {
            const retried = await retryVoiceCapture(capture.id, confirmDestination);
            setCapture(retried);
            setPhase('transcribing');
        } catch (error) {
            const code = error instanceof VoiceApiError ? error.code : 'retry_failed';
            if (code === 'destination_changed') {
                setNeedsDestinationConfirm(true);
            } else {
                setErrorCode(code);
            }
        }
    };

    const handleCopyTranscript = async () => {
        if (!capture?.transcript || typeof navigator === 'undefined' || !navigator.clipboard) {
            return;
        }
        await navigator.clipboard.writeText(capture.transcript);
        setCopied(true);
        onNotice?.(t('copied'));
        window.setTimeout(() => setCopied(false), 1800);
    };

    const handleDialogChange = (nextOpen: boolean) => {
        if (!nextOpen && (phase === 'starting' || phase === 'recording' || phase === 'paused')) {
            return;
        }
        if (!nextOpen && phase === 'uploading') {
            uploadAbortRef.current?.abort();
        }
        onOpenChange(nextOpen);
    };

    const resetToIdle = () => {
        setCapture(null);
        setActiveDraft(null);
        setErrorCode(null);
        setNeedsDestinationConfirm(false);
        setWaveformPeaks([]);
        setConfirmDiscard(false);
        setPlaybackSecond(null);
        setPhase('idle');
        void refreshDrafts();
    };

    const resolveErrorMessage = useCallback(
        (code: string | null): string | null => {
            if (!code) {
                return null;
            }
            const known = [
                'microphone_denied',
                'microphone_unsupported',
                'microphone_failed',
                'max_size',
                'max_chunks',
                'max_duration',
                'invalid_audio',
                'unsupported',
                'empty',
                'rate_limited',
                'not_configured',
                'missing_api_key',
                'credentials',
                'actor_not_allowed',
                'speech_not_configured',
                'budget_exceeded',
                'uncertain_run_pending',
                'ai_disabled',
                'destination_changed',
                'transcription_failed',
                'audio_expired',
            ] as const;
            if ((known as readonly string[]).includes(code)) {
                return t(`errors.${code}`);
            }
            return t('errors.upload_failed');
        },
        [t],
    );

    const errorMessage = useMemo(() => resolveErrorMessage(errorCode), [errorCode, resolveErrorMessage]);

    const uploadPercent =
        uploadProgress.total > 0 ? Math.min(100, Math.round((uploadProgress.done / uploadProgress.total) * 100)) : 0;

    return (
        <Dialog open={open} onOpenChange={handleDialogChange}>
            <DialogContent
                sheet={true}
                closeLabel={
                    phase === 'starting' || phase === 'recording' || phase === 'paused' ? null : common('close')
                }
                className="max-h-[88dvh] gap-5 overflow-y-auto p-6 lg:max-w-md"
            >
                <DialogTitle className="flex items-center gap-2 text-base font-semibold">
                    <Mic className="size-4 text-accent" aria-hidden />
                    <span>{t('title')}</span>
                </DialogTitle>
                <DialogDescription className="sr-only">{t('subtitle')}</DialogDescription>

                <input
                    ref={fileInputRef}
                    type="file"
                    accept=".m4a,.mp3,.wav,.ogg,.webm,.flac,audio/*"
                    onChange={handleImportFile}
                    className="sr-only"
                    aria-label={t('importAudio')}
                />

                {errorMessage && (
                    <div
                        role="alert"
                        className="flex items-start gap-2.5 rounded-xl border border-danger/30 bg-danger/8 px-3.5 py-2.5 text-sm text-danger"
                    >
                        <AlertCircle className="mt-0.5 size-4 shrink-0" aria-hidden />
                        <p className="leading-relaxed">{errorMessage}</p>
                    </div>
                )}

                {phase === 'idle' && (
                    <div className="grid gap-5">
                        {recoveredDrafts.length > 0 && (
                            <section
                                aria-label={t('recoveredHeading')}
                                className="grid gap-2.5 rounded-2xl border border-accent/25 bg-accent/6 p-3.5"
                            >
                                <p className="text-xs font-medium text-accent">{t('recoveredHeading')}</p>
                                {recoveredDrafts.map((draft) => (
                                    <div key={draft.id} className="grid gap-2.5 rounded-xl bg-surface/80 p-3">
                                        <div className="flex items-center justify-between gap-2 text-xs text-text-muted">
                                            <span className="flex items-center gap-1.5 truncate font-medium text-text">
                                                <FileAudio className="size-3.5 shrink-0 text-accent" aria-hidden />
                                                <span className="truncate">{draft.filename}</span>
                                            </span>
                                            <span className="shrink-0 tabular-nums">
                                                {draft.durationSeconds > 0
                                                    ? `${formatClock(draft.durationSeconds)} · `
                                                    : ''}
                                                {formatMegabytes(draft.blob.size)}
                                            </span>
                                        </div>
                                        <div className="flex flex-wrap items-center gap-1.5">
                                            <Button size="sm" onClick={() => void handleUploadDraftClick(draft)}>
                                                <Upload className="size-3.5" aria-hidden />
                                                {t('uploadAndTranscribe')}
                                            </Button>
                                            <Button
                                                size="sm"
                                                variant="outline"
                                                onClick={() => downloadVoiceDraft(draft)}
                                            >
                                                <Download className="size-3.5" aria-hidden />
                                                {t('download')}
                                            </Button>
                                            <Button
                                                size="sm"
                                                variant="ghost"
                                                onClick={() => void handleDiscardDraft(draft)}
                                            >
                                                <Trash2 className="size-3.5" aria-hidden />
                                                {t('discard')}
                                            </Button>
                                        </div>
                                    </div>
                                ))}
                            </section>
                        )}

                        <div className="flex flex-col items-center gap-2 text-center">
                            <RadialVoiceMeter
                                state="idle"
                                levels={EMPTY_LEVELS}
                                label={t('startRecording')}
                                onPress={() => void handleStartRecording()}
                            />
                            <span className="-mt-2 text-sm font-medium text-text">{t('tapToRecord')}</span>
                            <button
                                type="button"
                                onClick={() => fileInputRef.current?.click()}
                                className="mt-1 inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-xs text-text-muted transition-colors hover:bg-muted hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50"
                            >
                                <Upload className="size-3.5" aria-hidden />
                                <span>{t('importAudio')}</span>
                            </button>
                        </div>

                        <div className="grid justify-items-center gap-3 border-t border-border/70 pt-4">
                            <Segmented
                                label={t('modeLabel')}
                                value={mode}
                                options={modeOptions}
                                onChange={(next) => {
                                    setMode(next);
                                    setDiarize(next === 'meeting');
                                }}
                                className="max-w-full overflow-x-auto justify-self-center"
                            />
                            {mode === 'meeting' && (
                                <label className="inline-flex cursor-pointer items-center gap-2 text-xs text-text-muted select-none hover:text-text">
                                    <Checkbox
                                        checked={diarize}
                                        onCheckedChange={(checked) => setDiarize(checked === true)}
                                    />
                                    <span>{t('diarizeLabel')}</span>
                                </label>
                            )}
                        </div>

                        {limits && !limits.speech_configured && (
                            <p className="text-center text-xs leading-relaxed text-text-muted">
                                {t('speechUnconfigured')}
                            </p>
                        )}
                    </div>
                )}

                {phase === 'starting' && (
                    <div className="flex flex-col items-center gap-3 py-4 text-center">
                        <RadialVoiceMeter
                            state="starting"
                            levels={EMPTY_LEVELS}
                            label={t('preparingMic')}
                            onPress={() => undefined}
                        />
                        <span className="-mt-2 text-sm font-medium text-text-muted">{t('preparingMic')}</span>
                    </div>
                )}

                {(phase === 'recording' || phase === 'paused') && (
                    <div className="flex flex-col items-center gap-3 py-1 text-center">
                        <span
                            aria-live="polite"
                            className="inline-flex items-center gap-2 rounded-full bg-[var(--voice-rec)]/12 px-3 py-1 text-xs font-medium text-[var(--voice-rec-hi)] ring-1 ring-[var(--voice-rec)]/25"
                        >
                            <span
                                aria-hidden
                                className={
                                    phase === 'recording'
                                        ? 'size-2 animate-pulse rounded-full bg-[var(--voice-rec-hi)]'
                                        : 'size-2 rounded-full bg-[var(--voice-rec-hi)]/45'
                                }
                            />
                            <span>{phase === 'recording' ? t('listening') : t('paused')}</span>
                        </span>

                        <RadialVoiceMeter
                            state={phase}
                            levels={audioLevels}
                            label={t('stop')}
                            onPress={stopRecording}
                        />

                        <div className="-mt-2 grid justify-items-center gap-1.5">
                            <div className="rounded-full bg-surface-raised/80 px-5 py-1.5 text-3xl font-bold tracking-tight text-[var(--voice-rec-hi)] tabular-nums ring-1 ring-border/70">
                                {formatClock(elapsedSeconds)}
                            </div>
                            <span className="text-xs font-medium text-text-muted">
                                {phase === 'recording' ? t('tapToStop') : t('paused')}
                            </span>
                        </div>

                        {(elapsedSeconds >= stopSeconds - 60 || recordedBytes >= stopBytes * 0.85) && (
                            <p className="text-xs text-text-muted tabular-nums">
                                {formatClock(stopSeconds - elapsedSeconds)} · {formatMegabytes(recordedBytes)} /{' '}
                                {formatMegabytes(stopBytes)}
                            </p>
                        )}

                        {autoPausedNotice && <p className="text-xs text-text-muted">{t('autoPausedHint')}</p>}

                        {confirmDiscard ? (
                            <div className="flex w-full items-center justify-between gap-2 rounded-xl border border-danger/30 bg-danger/8 px-3.5 py-2.5 text-xs">
                                <span className="text-start font-medium text-danger">{t('discardPrompt')}</span>
                                <div className="flex shrink-0 items-center gap-1.5">
                                    <Button
                                        type="button"
                                        variant="secondary"
                                        size="sm"
                                        onClick={() => setConfirmDiscard(false)}
                                    >
                                        {t('keepRecording')}
                                    </Button>
                                    <Button type="button" variant="outline" size="sm" onClick={handleCancelRecording}>
                                        {t('discard')}
                                    </Button>
                                </div>
                            </div>
                        ) : (
                            <div className="grid w-full grid-cols-2 gap-2.5 pt-2">
                                {phase === 'recording' ? (
                                    <Button type="button" variant="secondary" onClick={handlePauseRecording}>
                                        <Pause className="size-4" aria-hidden />
                                        {t('pause')}
                                    </Button>
                                ) : (
                                    <Button type="button" variant="secondary" onClick={handleResumeRecording}>
                                        <Play className="size-4" aria-hidden />
                                        {t('resume')}
                                    </Button>
                                )}
                                <Button type="button" variant="outline" onClick={handleCancelRecording}>
                                    <Trash2 className="size-4" aria-hidden />
                                    {common('cancel')}
                                </Button>
                            </div>
                        )}
                    </div>
                )}

                {phase === 'draft_review' && activeDraft && (
                    <div className="grid gap-4">
                        <div className="grid gap-3 rounded-2xl bg-surface/80 p-3.5 ring-1 ring-border/70">
                            <div className="flex items-center justify-between gap-3 text-sm">
                                <span className="flex min-w-0 items-center gap-2 font-medium">
                                    <FileAudio className="size-4 shrink-0 text-accent" aria-hidden />
                                    <span className="truncate">{activeDraft.filename}</span>
                                </span>
                                <span className="shrink-0 text-xs text-text-muted tabular-nums">
                                    {formatMegabytes(activeDraft.blob.size)}
                                </span>
                            </div>

                            {previewUrl && (
                                <>
                                    <audio
                                        ref={previewAudioRef}
                                        src={previewUrl}
                                        preload="metadata"
                                        onPlay={() => setPreviewPlaying(true)}
                                        onPause={() => setPreviewPlaying(false)}
                                        onEnded={() => {
                                            setPreviewPlaying(false);
                                            setPreviewProgress(0);
                                            setPreviewCurrentSec(0);
                                        }}
                                        onLoadedMetadata={(event) => {
                                            const dur = event.currentTarget.duration;
                                            if (Number.isFinite(dur) && dur > 0) {
                                                setPreviewDurationSec(dur);
                                            }
                                        }}
                                        onTimeUpdate={(event) => {
                                            const el = event.currentTarget;
                                            const total =
                                                Number.isFinite(el.duration) && el.duration > 0
                                                    ? el.duration
                                                    : previewDurationSec || activeDraft.durationSeconds;
                                            setPreviewCurrentSec(el.currentTime);
                                            setPreviewProgress(total > 0 ? Math.min(1, el.currentTime / total) : 0);
                                        }}
                                        className="hidden"
                                    />
                                    <div className="flex items-center gap-2.5">
                                        <Button
                                            type="button"
                                            variant="outline"
                                            size="icon-sm"
                                            aria-label={previewPlaying ? t('pause') : t('playPreview')}
                                            onClick={handleTogglePreview}
                                            className="rounded-full"
                                        >
                                            {previewPlaying ? (
                                                <Pause className="size-3.5" aria-hidden />
                                            ) : (
                                                <Play className="size-3.5" aria-hidden />
                                            )}
                                        </Button>
                                        <WaveformStrip
                                            peaks={waveformPeaks}
                                            mode="playback"
                                            progress={previewProgress}
                                            onSeek={handleSeekPreview}
                                            label={t('previewScrubber')}
                                            className="h-8 flex-1"
                                        />
                                        <span className="shrink-0 text-xs text-text-muted tabular-nums">
                                            {formatClock(
                                                previewPlaying || previewCurrentSec > 0
                                                    ? previewCurrentSec
                                                    : previewDurationSec || activeDraft.durationSeconds,
                                            )}
                                        </span>
                                    </div>
                                </>
                            )}
                        </div>

                        {activeDraft.capturedAtUncertain && (
                            <div className="flex items-center justify-between gap-3 rounded-xl bg-surface/50 px-3.5 py-2.5 ring-1 ring-border/60">
                                <span className="text-xs text-text-muted">{t('confirmCaptureDate')}</span>
                                <DatePicker
                                    value={importDateValue || null}
                                    onChange={(next) => {
                                        if (next) {
                                            setImportDateValue(next);
                                            setDateConfirmed(true);
                                        }
                                    }}
                                    label={t('confirmCaptureDate')}
                                    today={todayLocal}
                                    size="sm"
                                />
                            </div>
                        )}

                        <div className="flex flex-wrap items-center gap-2 pt-1">
                            <Button
                                type="button"
                                className="flex-1"
                                onClick={() => void handleUploadDraftClick(activeDraft)}
                            >
                                <Upload className="size-4" aria-hidden />
                                {t('uploadAndTranscribe')}
                            </Button>
                            <Button
                                type="button"
                                variant="outline"
                                size="icon"
                                aria-label={t('download')}
                                title={t('download')}
                                onClick={() => downloadVoiceDraft(activeDraft)}
                            >
                                <Download className="size-4" aria-hidden />
                            </Button>
                            <Button
                                type="button"
                                variant="ghost"
                                size="icon"
                                aria-label={t('discard')}
                                title={t('discard')}
                                onClick={() => void handleDiscardDraft(activeDraft)}
                            >
                                <Trash2 className="size-4" aria-hidden />
                            </Button>
                        </div>
                    </div>
                )}

                {phase === 'uploading' && (
                    <div className="flex flex-col items-center gap-3.5 py-5 text-center">
                        <div className="grid size-16 place-items-center rounded-full bg-accent/12 text-accent ring-4 ring-accent/15">
                            <LoaderCircle className="size-7 animate-spin" aria-hidden />
                        </div>
                        <p className="text-sm font-medium">{t('uploading')}</p>
                        <div className="h-1.5 w-full overflow-hidden rounded-full bg-surface-raised">
                            <div
                                className="h-full bg-accent transition-[width] duration-200"
                                style={{ width: `${uploadPercent}%` }}
                            />
                        </div>
                        <p className="text-xs text-text-muted tabular-nums">
                            {t('uploadProgress', {
                                done: uploadProgress.done,
                                total: uploadProgress.total,
                            })}
                        </p>
                    </div>
                )}

                {phase === 'transcribing' && (
                    <div className="flex flex-col items-center gap-3 py-6 text-center">
                        <div className="relative grid size-16 place-items-center rounded-full bg-accent/12 text-accent ring-4 ring-accent/15">
                            <span aria-hidden className="absolute inset-0 animate-ping rounded-full bg-accent/12" />
                            <LoaderCircle className="relative size-7 animate-spin" aria-hidden />
                        </div>
                        <p className="text-sm font-medium">{t('transcribing')}</p>
                        <p className="max-w-xs text-xs leading-relaxed text-text-muted">{t('transcribingHint')}</p>
                    </div>
                )}

                {phase === 'result' && capture && (
                    <div className="grid gap-4">
                        {capture.status === 'transcribed' || capture.status === 'ready' ? (
                            <>
                                {capture.has_audio && (
                                    <audio
                                        ref={resultAudioRef}
                                        controls
                                        preload="none"
                                        src={`/voice/captures/${capture.id}/audio`}
                                        onTimeUpdate={(event) => setPlaybackSecond(event.currentTarget.currentTime)}
                                        className="w-full"
                                    />
                                )}
                                <div
                                    dir="auto"
                                    className="max-h-72 overflow-y-auto rounded-2xl bg-surface/70 p-4 text-sm leading-relaxed ring-1 ring-border/70"
                                >
                                    {capture.segments.length > 0 ? (
                                        <div className="grid gap-3">
                                            {capture.segments.map((segment, index) => {
                                                const active =
                                                    playbackSecond !== null &&
                                                    playbackSecond >= segment.start_seconds &&
                                                    playbackSecond <= segment.end_seconds;
                                                return (
                                                    <div
                                                        key={`${segment.start_seconds}-${index}`}
                                                        className={
                                                            active
                                                                ? 'grid gap-0.5 rounded-xl bg-accent/10 px-2.5 py-2 ring-1 ring-accent/25'
                                                                : 'grid gap-0.5 px-1'
                                                        }
                                                    >
                                                        <div className="flex items-center gap-2 text-xs text-text-muted">
                                                            {segment.speaker && (
                                                                <span className="font-medium text-accent">
                                                                    {segment.speaker}
                                                                </span>
                                                            )}
                                                            {capture.has_audio ? (
                                                                <button
                                                                    type="button"
                                                                    onClick={() =>
                                                                        handleSeekResultSegment(segment.start_seconds)
                                                                    }
                                                                    title={t('jumpToTimestamp')}
                                                                    className="rounded px-1 py-0.5 tabular-nums transition-colors hover:bg-muted hover:text-text"
                                                                >
                                                                    {formatClock(segment.start_seconds)}
                                                                </button>
                                                            ) : (
                                                                <span className="tabular-nums">
                                                                    {formatClock(segment.start_seconds)}
                                                                </span>
                                                            )}
                                                        </div>
                                                        <p className="whitespace-pre-wrap">{segment.text}</p>
                                                    </div>
                                                );
                                            })}
                                        </div>
                                    ) : (
                                        <p className="whitespace-pre-wrap">{capture.transcript ?? ''}</p>
                                    )}
                                </div>
                                <div className="flex flex-wrap items-center justify-between gap-2">
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="sm"
                                        onClick={() => void handleCopyTranscript()}
                                    >
                                        {copied ? (
                                            <Check className="size-3.5 text-accent" aria-hidden />
                                        ) : (
                                            <Copy className="size-3.5" aria-hidden />
                                        )}
                                        {copied ? t('copied') : t('copyTranscript')}
                                    </Button>
                                    <Button type="button" size="sm" onClick={resetToIdle}>
                                        <Mic className="size-3.5" aria-hidden />
                                        {t('newRecording')}
                                    </Button>
                                </div>
                            </>
                        ) : (
                            <div className="grid gap-3 rounded-2xl border border-danger/30 bg-danger/5 p-4">
                                <p className="text-sm font-medium text-danger">
                                    {resolveErrorMessage(capture.error_code) ?? t('errors.transcription_failed')}
                                </p>
                                {needsDestinationConfirm && (
                                    <div className="grid gap-2 rounded-xl bg-surface p-3 text-xs text-text-muted ring-1 ring-border/70">
                                        <p>{t('destinationChangedConfirm')}</p>
                                        <Button
                                            type="button"
                                            size="sm"
                                            onClick={() => void handleRetryTranscription(true)}
                                        >
                                            {t('confirmAndRetry')}
                                        </Button>
                                    </div>
                                )}
                                <div className="flex flex-wrap items-center gap-2">
                                    {capture.has_audio && !needsDestinationConfirm && (
                                        <Button
                                            type="button"
                                            size="sm"
                                            onClick={() => void handleRetryTranscription(false)}
                                        >
                                            <RotateCcw className="size-3.5" aria-hidden />
                                            {common('retry')}
                                        </Button>
                                    )}
                                    <Button type="button" variant="outline" size="sm" onClick={resetToIdle}>
                                        {t('newRecording')}
                                    </Button>
                                </div>
                            </div>
                        )}
                    </div>
                )}
            </DialogContent>
        </Dialog>
    );
}
