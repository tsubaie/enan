import { Check } from 'lucide-react';
import { Fragment } from 'react';

import { cn } from '@/lib/cn';
import { useCount } from '@/lib/format';

export type VoicePipelineStage = 'uploading' | 'transcribing' | 'planning' | 'ready';

type StepDef = {
    key: VoicePipelineStage;
    label: string;
};

type Props = {
    stage: VoicePipelineStage;
    includePlanning: boolean;
    labels: {
        upload: string;
        transcribe: string;
        draft: string;
        ready: string;
    };
    uploadPercent?: number;
    subtitle?: string | null;
    className?: string;
};

// Pure horizontal progress stepper for the voice capture pipeline (ADR 0085).
// Automatically mirrors in RTL via flex layout and uses Enan's obsidian + champagne-gold palette.
export function VoiceProgressStepper({ stage, includePlanning, labels, uploadPercent, subtitle, className }: Props) {
    const count = useCount();

    const steps: StepDef[] = includePlanning
        ? [
              { key: 'uploading', label: labels.upload },
              { key: 'transcribing', label: labels.transcribe },
              { key: 'planning', label: labels.draft },
              { key: 'ready', label: labels.ready },
          ]
        : [
              { key: 'uploading', label: labels.upload },
              { key: 'transcribing', label: labels.transcribe },
              { key: 'ready', label: labels.ready },
          ];

    const normalizedStage: VoicePipelineStage = !includePlanning && stage === 'planning' ? 'ready' : stage;
    const activeIndex = Math.max(
        0,
        steps.findIndex((step) => step.key === normalizedStage),
    );
    const allDone = normalizedStage === 'ready';

    return (
        <div className={cn('grid w-full justify-items-center gap-4', className)}>
            <ol className="flex w-full items-start" role="list">
                {steps.map((step, index) => {
                    const completed = allDone ? index <= activeIndex : index < activeIndex;
                    const active = !allDone && index === activeIndex;
                    const isLast = index === steps.length - 1;

                    return (
                        <Fragment key={step.key}>
                            <li
                                aria-current={active ? 'step' : undefined}
                                className="flex shrink-0 flex-col items-center gap-2"
                            >
                                <span
                                    className={cn(
                                        'relative grid size-9 place-items-center rounded-full text-xs font-semibold tabular-nums transition-all duration-300',
                                        completed && 'bg-accent text-on-accent shadow-xs',
                                        active &&
                                            'border-2 border-accent bg-accent/14 text-accent ring-4 ring-accent/15',
                                        !completed && !active && 'border border-border bg-surface text-text-muted/65',
                                    )}
                                >
                                    {active && (
                                        <span
                                            aria-hidden
                                            className="pointer-events-none absolute -inset-1.5 rounded-full border border-accent/35 motion-safe:animate-ping"
                                        />
                                    )}
                                    {completed ? (
                                        <Check className="size-4" strokeWidth={2.5} aria-hidden />
                                    ) : (
                                        <span>{count(index + 1)}</span>
                                    )}
                                </span>
                                <span
                                    className={cn(
                                        'text-center text-xs transition-colors duration-200',
                                        completed || active ? 'font-medium text-text' : 'text-text-muted/65',
                                    )}
                                >
                                    {step.label}
                                </span>
                            </li>
                            {!isLast && (
                                <li
                                    aria-hidden
                                    className={cn(
                                        'mx-1.5 mt-[17px] h-0.5 flex-1 rounded-full transition-colors duration-300',
                                        index < activeIndex || allDone ? 'bg-accent/80' : 'bg-border/60',
                                    )}
                                />
                            )}
                        </Fragment>
                    );
                })}
            </ol>

            {stage === 'uploading' && uploadPercent !== undefined && (
                <div className="h-1 w-full max-w-xs overflow-hidden rounded-full bg-surface-raised">
                    <div
                        className="h-full rounded-full bg-accent transition-[width] duration-200"
                        style={{ width: `${uploadPercent}%` }}
                    />
                </div>
            )}

            {subtitle && (
                <p role="status" className="text-center text-xs text-text-muted tabular-nums">
                    {subtitle}
                </p>
            )}
        </div>
    );
}
