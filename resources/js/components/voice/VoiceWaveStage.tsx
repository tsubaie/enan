import { LoaderCircle, Mic, Pause, Play, Send, Square, Trash2, Upload } from 'lucide-react';
import { memo, useId, type ReactNode } from 'react';

import { cn } from '@/lib/cn';

const WAVE_WIDTH = 440;
const WAVE_HEIGHT = 176;

type WaveLayer = {
    idleY: number;
    activeY: number;
    baseAmp: number;
    voiceAmp: number;
    freq: number;
    speed: number;
    offset: number;
    idleOpacity: number;
    activeOpacity: number;
};

const LAYERS: WaveLayer[] = [
    {
        idleY: 112,
        activeY: 64,
        baseAmp: 6,
        voiceAmp: 24,
        freq: 1.45,
        speed: 0.72,
        offset: 0.0,
        idleOpacity: 0.08,
        activeOpacity: 0.16,
    },
    {
        idleY: 124,
        activeY: 78,
        baseAmp: 7,
        voiceAmp: 28,
        freq: 1.95,
        speed: -1.0,
        offset: 1.8,
        idleOpacity: 0.13,
        activeOpacity: 0.25,
    },
    {
        idleY: 136,
        activeY: 94,
        baseAmp: 6,
        voiceAmp: 22,
        freq: 2.35,
        speed: 1.3,
        offset: 3.5,
        idleOpacity: 0.2,
        activeOpacity: 0.38,
    },
    {
        idleY: 148,
        activeY: 110,
        baseAmp: 5,
        voiceAmp: 15,
        freq: 1.75,
        speed: -0.85,
        offset: 5.1,
        idleOpacity: 0.34,
        activeOpacity: 0.64,
    },
];

function buildWavePath(layer: WaveLayer, isActive: boolean, energy: number, phase: number): string {
    const clampedEnergy = Math.max(0, Math.min(1, energy));
    const amp = (isActive ? layer.baseAmp : layer.baseAmp * 0.65) + clampedEnergy * layer.voiceAmp;
    const lift = clampedEnergy * 16;
    const baseY = (isActive ? layer.activeY : layer.idleY) - lift;
    const steps = 28;
    const parts: string[] = [];

    for (let i = 0; i <= steps; i += 1) {
        const t = i / steps;
        const x = t * WAVE_WIDTH;
        const theta = t * Math.PI * 2 * layer.freq + phase * layer.speed + layer.offset;
        const harmonic = Math.sin(theta * 0.55 + layer.offset) * (amp * 0.36);
        const y = Math.max(12, Math.min(WAVE_HEIGHT - 10, baseY + Math.sin(theta) * amp + harmonic));
        parts.push(i === 0 ? `M 0 ${y.toFixed(1)}` : `L ${x.toFixed(1)} ${y.toFixed(1)}`);
    }

    parts.push(`L ${WAVE_WIDTH} ${WAVE_HEIGHT} L 0 ${WAVE_HEIGHT} Z`);
    return parts.join(' ');
}

export type VoiceWaveStageProps = {
    state: 'idle' | 'starting' | 'recording' | 'paused';
    /** Formatted clock string, e.g. "0:06". */
    clock: string;
    /** Normalized microphone energy in [0, 1]. */
    energy: number;
    /** Continuous animation phase in radians. */
    phase: number;
    /** Optional upper slot (e.g., mode selector in idle state). */
    controls?: ReactNode;
    /** Optional subtle hint shown under the focal stage (speech unconfigured, limit warning, auto-pause). */
    hint?: string | null;
    /** Whether the inline discard confirmation strip is active. */
    confirmDiscard: boolean;
    labels: {
        startRecording: string;
        preparingMic: string;
        importAudio: string;
        listening: string;
        paused: string;
        pause: string;
        resume: string;
        delete: string;
        stop: string;
        send: string;
        discardPrompt: string;
        keep: string;
        discard: string;
    };
    onStart: () => void;
    onImport: () => void;
    onPause: () => void;
    onResume: () => void;
    onStop: () => void;
    onSend: () => void;
    onDelete: () => void;
    onCancelDiscard: () => void;
};

/**
 * Unified obsidian & champagne-gold wave capture canvas.
 * Keeps the primary Record/Stop orb anchored in the exact same optical center across
 * Idle, Preparing, Recording, and Paused states so tapping start and stop never moves.
 */
export const VoiceWaveStage = memo(function VoiceWaveStage({
    state,
    clock,
    energy,
    phase,
    controls,
    hint,
    confirmDiscard,
    labels,
    onStart,
    onImport,
    onPause,
    onResume,
    onStop,
    onSend,
    onDelete,
    onCancelDiscard,
}: VoiceWaveStageProps) {
    const gradientId = useId();
    const isIdle = state === 'idle';
    const isStarting = state === 'starting';
    const isRecording = state === 'recording';
    const isLive = state === 'recording' || state === 'paused';
    const liveEnergy = isRecording ? energy : 0;
    const ringScale = isRecording ? 1 + liveEnergy * 0.18 : 1;

    return (
        <div className="relative -mx-6 -mb-6 mt-1 flex min-h-[348px] flex-col justify-between overflow-hidden rounded-b-2xl pt-1">
            {/* Layered translucent champagne-gold -> bronze wave horizon anchored at bottom */}
            <svg
                viewBox={`0 0 ${WAVE_WIDTH} ${WAVE_HEIGHT}`}
                preserveAspectRatio="none"
                aria-hidden={true}
                className="pointer-events-none absolute inset-x-0 bottom-0 h-[176px] w-full"
            >
                <defs>
                    <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
                        <stop offset="0%" stopColor="var(--voice-rec-crest)" stopOpacity="0.88" />
                        <stop offset="52%" stopColor="var(--voice-rec)" stopOpacity="0.92" />
                        <stop offset="100%" stopColor="var(--voice-rec-deep)" stopOpacity="1" />
                    </linearGradient>
                </defs>
                {LAYERS.map((layer, index) => (
                    <path
                        key={index}
                        d={buildWavePath(layer, isLive || isStarting, liveEnergy, phase)}
                        fill={`url(#${gradientId})`}
                        fillOpacity={
                            isRecording
                                ? layer.activeOpacity
                                : isLive || isStarting
                                  ? layer.activeOpacity * 0.72
                                  : layer.idleOpacity
                        }
                    />
                ))}
            </svg>

            {/* Top slot: mode picker in idle, compact live status badge while recording */}
            <div className="relative z-10 flex min-h-9 flex-col items-center justify-center px-6 pt-1 text-center">
                {isIdle && controls}

                {isLive && (
                    <span
                        aria-live="polite"
                        className="inline-flex items-center gap-2 rounded-full bg-[var(--accent)]/12 px-3.5 py-1 text-xs font-medium text-[var(--voice-rec-crest)] ring-1 ring-[var(--accent)]/28"
                    >
                        <span
                            aria-hidden={true}
                            className={cn(
                                'size-2 rounded-full',
                                isRecording
                                    ? 'animate-pulse bg-[var(--voice-rec-hi)]'
                                    : 'bg-[var(--voice-rec-crest)]/45',
                            )}
                        />
                        <span>{isRecording ? labels.listening : labels.paused}</span>
                    </span>
                )}
            </div>

            {/* Anchored optical-center orb: same exact button starts AND stops recording */}
            <div className="relative z-10 flex flex-1 flex-col items-center justify-center gap-3 px-6 py-3 text-center">
                <div className="relative grid place-items-center">
                    <span
                        aria-hidden={true}
                        className="pointer-events-none absolute size-[110px] rounded-full border border-[var(--accent)]/20 bg-[var(--accent)]/7 transition-transform duration-100 ease-out"
                        style={{ transform: `scale(${ringScale.toFixed(3)})` }}
                    />
                    <button
                        type="button"
                        aria-label={isStarting ? labels.preparingMic : isLive ? labels.stop : labels.startRecording}
                        disabled={isStarting}
                        onClick={isLive ? onStop : onStart}
                        className="group press relative z-10 grid size-[84px] place-items-center rounded-full bg-[radial-gradient(circle_at_30%_26%,var(--voice-rec-crest),var(--voice-rec))] text-[var(--on-accent)] shadow-[inset_0_1px_1px_rgb(255_255_255/0.35),0_10px_24px_-8px_var(--voice-rec-glow)] ring-1 ring-[var(--voice-rec-crest)]/40 transition-all duration-150 outline-none hover:brightness-106 active:scale-95 focus-visible:ring-3 focus-visible:ring-ring/60 disabled:cursor-wait"
                    >
                        {isStarting ? (
                            <LoaderCircle className="size-7 animate-spin" strokeWidth={2.2} aria-hidden={true} />
                        ) : isLive ? (
                            <Square className="size-6 rounded-[3px] fill-current" aria-hidden={true} />
                        ) : (
                            <Mic
                                className="size-8 transition-transform duration-150 group-hover:scale-105"
                                strokeWidth={2}
                                aria-hidden={true}
                            />
                        )}
                    </button>
                </div>

                {isLive ? (
                    <div className="grid gap-0.5 pt-0.5">
                        <div className="text-3xl font-bold tracking-tight text-[var(--voice-rec-crest)] tabular-nums">
                            {clock}
                        </div>
                        <span className="text-xs font-medium text-text-muted">{labels.stop}</span>
                    </div>
                ) : (
                    <div className="grid gap-1 pt-0.5">
                        <span className="text-sm font-semibold text-text">
                            {isStarting ? labels.preparingMic : labels.startRecording}
                        </span>
                        {isIdle && (
                            <button
                                type="button"
                                onClick={onImport}
                                className="mx-auto inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-xs font-medium text-text-muted transition-colors hover:bg-surface-raised/80 hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50"
                            >
                                <Upload className="size-3.5 text-accent" aria-hidden={true} />
                                <span>{labels.importAudio}</span>
                            </button>
                        )}
                    </div>
                )}

                {hint && <p className="max-w-xs text-xs leading-relaxed text-text-muted tabular-nums">{hint}</p>}
            </div>

            {/* Bottom wave dock: secondary obsidian-glass controls (Delete | Pause/Resume | Send) while live */}
            <div className="relative z-10 min-h-[72px] w-full px-5 pb-5">
                {isLive && confirmDiscard && (
                    <div className="flex items-center justify-between gap-2 rounded-2xl bg-[#101419]/80 px-4 py-2.5 text-xs text-text backdrop-blur-md ring-1 ring-white/14">
                        <span className="text-start font-medium">{labels.discardPrompt}</span>
                        <div className="flex shrink-0 items-center gap-1.5">
                            <button
                                type="button"
                                onClick={onCancelDiscard}
                                className="rounded-full bg-white/10 px-3 py-1.5 font-medium text-text transition-colors hover:bg-white/18"
                            >
                                {labels.keep}
                            </button>
                            <button
                                type="button"
                                onClick={onDelete}
                                className="rounded-full bg-[var(--accent)] px-3 py-1.5 font-semibold text-[var(--on-accent)] transition-opacity hover:opacity-90"
                            >
                                {labels.discard}
                            </button>
                        </div>
                    </div>
                )}

                {isLive && !confirmDiscard && (
                    <div className="flex items-center justify-center gap-2.5">
                        <button
                            type="button"
                            onClick={onDelete}
                            className="press inline-flex h-10 min-w-[92px] items-center justify-center gap-1.5 rounded-full bg-[#101419]/70 px-3.5 text-xs font-medium text-[#f1f3f5] backdrop-blur-md ring-1 ring-white/14 transition-colors hover:bg-[#101419]/85 focus-visible:ring-3 focus-visible:ring-ring/60"
                        >
                            <Trash2 className="size-3.5 text-[#f1f3f5]/80" aria-hidden={true} />
                            <span>{labels.delete}</span>
                        </button>

                        <button
                            type="button"
                            onClick={isRecording ? onPause : onResume}
                            className="press inline-flex h-10 min-w-[104px] items-center justify-center gap-1.5 rounded-full bg-[#101419]/70 px-4 text-xs font-medium text-[#f1f3f5] backdrop-blur-md ring-1 ring-white/14 transition-colors hover:bg-[#101419]/85 focus-visible:ring-3 focus-visible:ring-ring/60"
                        >
                            {isRecording ? (
                                <>
                                    <Pause className="size-3.5 text-[var(--voice-rec-crest)]" aria-hidden={true} />
                                    <span>{labels.pause}</span>
                                </>
                            ) : (
                                <>
                                    <Play className="size-3.5 text-[var(--voice-rec-crest)]" aria-hidden={true} />
                                    <span>{labels.resume}</span>
                                </>
                            )}
                        </button>

                        <button
                            type="button"
                            onClick={onSend}
                            className="press inline-flex h-10 min-w-[92px] items-center justify-center gap-1.5 rounded-full bg-[#101419]/70 px-3.5 text-xs font-medium text-[#f1f3f5] backdrop-blur-md ring-1 ring-white/14 transition-colors hover:bg-[#101419]/85 focus-visible:ring-3 focus-visible:ring-ring/60"
                        >
                            <Send
                                className="size-3.5 text-[var(--voice-rec-crest)] rtl:-scale-x-100"
                                aria-hidden={true}
                            />
                            <span>{labels.send}</span>
                        </button>
                    </div>
                )}
            </div>
        </div>
    );
});
