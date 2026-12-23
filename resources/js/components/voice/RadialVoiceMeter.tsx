import { LoaderCircle, Mic, Square } from 'lucide-react';
import { memo } from 'react';

import { cn } from '@/lib/cn';

const BAR_COUNT = 48;
const VIEW_SIZE = 220;
const CENTER = VIEW_SIZE / 2;
const INNER_RADIUS = 64;
const BASE_BAR_LEN = 5;
const MAX_EXTRA_LEN = 32;

const ANGLES = Array.from({ length: BAR_COUNT }, (_, index) => (index / BAR_COUNT) * Math.PI * 2 - Math.PI / 2);

export type RadialVoiceMeterProps = {
    /** Visual state of the recorder orb. */
    state: 'idle' | 'starting' | 'recording' | 'paused';
    /** Normalized audio magnitudes in [0, 1], length up to 48. */
    levels: number[];
    /** Accessible button label ("Start recording" or "Stop recording"). */
    label: string;
    /** Triggered when the center orb is tapped. */
    onPress: () => void;
};

/**
 * Circular radial audio visualizer wrapping a single focal record/stop orb.
 * Pure SVG driven by live Web Audio AnalyserNode magnitudes during recording.
 */
export const RadialVoiceMeter = memo(function RadialVoiceMeter({
    state,
    levels,
    label,
    onPress,
}: RadialVoiceMeterProps) {
    const isRecording = state === 'recording';
    const isStarting = state === 'starting';
    const isActive = state === 'recording' || state === 'paused';

    let energy = 0;
    if (isRecording && levels.length > 0) {
        let sum = 0;
        for (let i = 0; i < levels.length; i += 1) {
            sum += levels[i];
        }
        energy = Math.min(1, sum / levels.length);
    }

    const haloScale = isRecording ? 1 + energy * 0.24 : 1;

    return (
        <div className="relative grid size-[216px] place-items-center select-none">
            {/* Subtle concentric halo that breathes softly with voice energy */}
            <span
                aria-hidden={true}
                className={cn(
                    'pointer-events-none absolute size-[118px] rounded-full transition-transform duration-100 ease-out',
                    isRecording
                        ? 'bg-[var(--voice-rec)]/9'
                        : isActive
                          ? 'bg-[var(--voice-rec)]/5'
                          : 'bg-[var(--voice-rec)]/4',
                )}
                style={{ transform: `scale(${haloScale.toFixed(3)})` }}
            />
            <span
                aria-hidden={true}
                className={cn(
                    'pointer-events-none absolute size-[94px] rounded-full transition-colors duration-150',
                    isRecording ? 'bg-[var(--voice-rec)]/13' : 'bg-[var(--voice-rec)]/7',
                )}
            />

            {/* Radial audio spikes ring */}
            <svg
                viewBox={`0 0 ${VIEW_SIZE} ${VIEW_SIZE}`}
                aria-hidden={true}
                className="pointer-events-none absolute inset-0 size-full overflow-visible"
            >
                {ANGLES.map((angle, index) => {
                    const magnitude = isRecording ? Math.max(0, Math.min(1, levels[index] ?? 0)) : 0;
                    const length =
                        state === 'idle' || isStarting
                            ? index % 2 === 0
                                ? 4
                                : 2.5
                            : BASE_BAR_LEN + magnitude * MAX_EXTRA_LEN;
                    const cos = Math.cos(angle);
                    const sin = Math.sin(angle);
                    const x1 = CENTER + cos * INNER_RADIUS;
                    const y1 = CENTER + sin * INNER_RADIUS;
                    const x2 = CENTER + cos * (INNER_RADIUS + length);
                    const y2 = CENTER + sin * (INNER_RADIUS + length);

                    return (
                        <line
                            key={index}
                            x1={x1.toFixed(2)}
                            y1={y1.toFixed(2)}
                            x2={x2.toFixed(2)}
                            y2={y2.toFixed(2)}
                            stroke="currentColor"
                            strokeWidth={isRecording && magnitude > 0.15 ? 2.4 : 2}
                            strokeLinecap="round"
                            className={cn(
                                'transition-opacity duration-150',
                                isRecording
                                    ? 'text-[var(--voice-rec-hi)]'
                                    : isActive
                                      ? 'text-[var(--voice-rec-hi)]/45'
                                      : 'text-[var(--voice-rec-hi)]/35',
                            )}
                            opacity={isRecording ? 0.48 + magnitude * 0.52 : undefined}
                        />
                    );
                })}
            </svg>

            {/* Focal center crimson record / stop orb */}
            <button
                type="button"
                aria-label={label}
                disabled={isStarting}
                onClick={onPress}
                className={cn(
                    'group press relative z-10 grid size-[76px] place-items-center rounded-full bg-[radial-gradient(circle_at_32%_28%,var(--voice-rec-hi),var(--voice-rec))] text-white shadow-[inset_0_1px_1px_rgb(255_255_255/0.25),0_6px_16px_-6px_var(--voice-rec-glow)] transition-all duration-150 outline-none focus-visible:ring-3 focus-visible:ring-ring/50 disabled:cursor-wait disabled:opacity-90',
                    isActive
                        ? 'hover:brightness-106 active:scale-95'
                        : 'ring-2 ring-[var(--voice-rec)]/15 hover:ring-[var(--voice-rec)]/28 hover:brightness-106 active:scale-95',
                )}
            >
                {isStarting ? (
                    <LoaderCircle className="size-7 animate-spin" strokeWidth={2} aria-hidden={true} />
                ) : isActive ? (
                    <Square className="size-6 rounded-[3px] fill-current" aria-hidden={true} />
                ) : (
                    <Mic
                        className="size-7 transition-transform duration-150 group-hover:scale-105"
                        strokeWidth={2}
                        aria-hidden={true}
                    />
                )}
            </button>
        </div>
    );
});
