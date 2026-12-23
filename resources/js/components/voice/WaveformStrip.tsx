import { memo } from 'react';

import { cn } from '@/lib/cn';

const LIVE_BARS = 44;

export type WaveformStripProps = {
    /** Normalized peak values in [0, 1]. */
    peaks: number[];
    /** Visual mode: scrolling live recording, paused, or interactive playback scrubber. */
    mode: 'recording' | 'paused' | 'playback';
    /** Playback progress in [0, 1] when `mode === 'playback'`. */
    progress?: number;
    /** Called with a normalized [0, 1] seek ratio when the user clicks the waveform in playback mode. */
    onSeek?: (ratio: number) => void;
    label?: string;
    className?: string;
};

/**
 * Compact amplitude waveform strip: scrolls live speech history during recording and
 * doubles as an interactive scrubber for previewing a local recording before upload.
 */
export const WaveformStrip = memo(function WaveformStrip({
    peaks,
    mode,
    progress = 0,
    onSeek,
    label,
    className,
}: WaveformStripProps) {
    // Pad on the leading edge while recording so new bars enter smoothly from the trailing side.
    const bars =
        mode === 'playback'
            ? peaks.length > 0
                ? peaks
                : Array.from({ length: 32 }, (_, idx) => 0.18 + ((idx * 17) % 10) * 0.04)
            : peaks.length >= LIVE_BARS
              ? peaks.slice(-LIVE_BARS)
              : [...Array.from({ length: LIVE_BARS - peaks.length }, () => 0), ...peaks];

    const clampedProgress = Math.max(0, Math.min(1, progress));
    const interactive = mode === 'playback' && typeof onSeek === 'function';

    const handleClick = (event: React.MouseEvent<HTMLDivElement>) => {
        if (!interactive) {
            return;
        }
        const rect = event.currentTarget.getBoundingClientRect();
        if (rect.width <= 0) {
            return;
        }
        const raw = (event.clientX - rect.left) / rect.width;
        const isRtl = typeof window !== 'undefined' && window.getComputedStyle(event.currentTarget).direction === 'rtl';
        const ratio = Math.max(0, Math.min(1, isRtl ? 1 - raw : raw));
        onSeek(ratio);
    };

    return (
        <div
            role={interactive ? 'slider' : undefined}
            aria-label={interactive ? label : undefined}
            aria-valuemin={interactive ? 0 : undefined}
            aria-valuemax={interactive ? 100 : undefined}
            aria-valuenow={interactive ? Math.round(clampedProgress * 100) : undefined}
            tabIndex={interactive ? 0 : undefined}
            onClick={handleClick}
            onKeyDown={
                interactive
                    ? (event) => {
                          if (event.key === 'ArrowRight') {
                              event.preventDefault();
                              onSeek(Math.min(1, clampedProgress + 0.05));
                          } else if (event.key === 'ArrowLeft') {
                              event.preventDefault();
                              onSeek(Math.max(0, clampedProgress - 0.05));
                          }
                      }
                    : undefined
            }
            className={cn(
                'flex h-10 w-full items-center gap-[3px] px-1',
                interactive && 'cursor-pointer rounded-lg outline-none focus-visible:ring-3 focus-visible:ring-ring/50',
                className,
            )}
        >
            {bars.map((peak, index) => {
                const heightPercent = Math.max(12, Math.min(100, Math.round(14 + peak * 86)));
                const ratio = bars.length > 1 ? index / (bars.length - 1) : 0;
                const played = mode === 'playback' && ratio <= clampedProgress;

                return (
                    <span
                        key={index}
                        aria-hidden={true}
                        className={cn(
                            'flex-1 rounded-full transition-[height,background-color] duration-100',
                            mode === 'recording'
                                ? peak > 0.06
                                    ? 'bg-[var(--voice-rec-hi)]'
                                    : 'bg-[var(--voice-rec-hi)]/28'
                                : mode === 'paused'
                                  ? 'bg-text-muted/35'
                                  : played
                                    ? 'bg-accent'
                                    : 'bg-text-muted/30',
                        )}
                        style={{ height: `${heightPercent}%` }}
                    />
                );
            })}
        </div>
    );
});
