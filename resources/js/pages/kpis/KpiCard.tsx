import { ArrowDown, ArrowUp, TrendingDown } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { MeterArc } from '@/components/Meter';
import { cn } from '@/lib/cn';

import { useKpiLabels } from './labels';
import type { Kpi } from './types';

// Ported from Enan's KpiCard (KPIS-B07): a scorecard tile answers four questions in the order they
// are asked. Which measure is this; how far through its target is it; what does it read against
// what was promised; and which way has it moved. The status rides the arc and the word beside the
// name, never the whole tile: when every tile shouts, nothing is left for the eye to catch on.
export function KpiCard({ kpi, today }: { kpi: Kpi; today: string }) {
    const t = useTranslations('kpis');
    const labels = useKpiLabels();
    const { meta } = kpi;

    return (
        <span data-kpi-tone={labels.tone(meta.status)} className="flex min-w-0 flex-1 flex-col gap-5">
            <span className="flex min-w-0 items-start justify-between gap-3">
                <span className="grid min-w-0 gap-1">
                    <span
                        dir="auto"
                        className="line-clamp-2 min-w-0 text-base leading-relaxed font-medium wrap-anywhere"
                    >
                        {kpi.name}
                    </span>
                    {/* Most measures are meant to rise, so the one that is not says so. */}
                    {kpi.direction === 'lower' && <LowerIsBetter className="font-light" />}
                </span>
                <span
                    className={cn(
                        'kpi-status shrink-0 rounded-full px-2.5 py-1 text-xs font-medium',
                        labels.chip(meta.status),
                    )}
                >
                    {labels.status(meta.status)}
                </span>
            </span>
            <span className="mt-auto flex items-center gap-5">
                {/* A measure with no target has no proportion to draw: the arc stays an empty track. */}
                <span className="kpi-dial relative grid size-[84px] shrink-0 place-items-center">
                    <MeterArc ratio={meta.achievement} tone={labels.tone(meta.status)} className="absolute inset-0" />
                    <span
                        className={cn(
                            'relative text-base leading-none font-semibold tabular-nums',
                            meta.achievement === null && 'text-text-muted',
                        )}
                    >
                        {meta.value === null ? (
                            <bdi dir="ltr">{t('notAvailable')}</bdi>
                        ) : meta.achievement === null ? (
                            '—'
                        ) : (
                            labels.percent(meta.achievement)
                        )}
                    </span>
                </span>
                <span className="grid min-w-0 gap-1">
                    <span className="flex flex-wrap items-baseline gap-x-2 gap-y-1">
                        <span
                            className={cn(
                                'text-[1.75rem] leading-none font-semibold tracking-tight',
                                meta.value === null && 'text-base text-text-muted',
                            )}
                        >
                            {meta.value === null ? t('notAvailable') : labels.value(meta.value, kpi.unit)}
                        </span>
                        <KpiChange kpi={kpi} />
                    </span>
                    {/* KPIS-B31: the last reading taken is still worth knowing, named as that, with its age. */}
                    {meta.value === null && meta.current !== null && meta.current_date !== null && (
                        <span className="truncate text-xs font-light text-text-muted tabular-nums">
                            {t('lastReading', {
                                value: labels.value(meta.current, kpi.unit),
                                age: labels.ago(meta.current_date, today),
                            })}
                        </span>
                    )}
                    <span className="truncate text-xs font-light text-text-muted tabular-nums">
                        {meta.effective_target === null || meta.effective_target_period === null
                            ? t('no_target')
                            : t('targetOf', {
                                  value: labels.value(meta.effective_target, kpi.unit),
                                  quarter: labels.period(meta.effective_target_period, kpi.frequency),
                              })}
                    </span>
                </span>
            </span>
        </span>
    );
}

/** The mark of a measure that is meant to go down. */
export function LowerIsBetter({ className }: { className?: string }) {
    const t = useTranslations('kpis');

    return (
        <span className={cn('inline-flex items-center gap-1.5 text-xs text-text-muted', className)}>
            <TrendingDown className="size-3.5 shrink-0" aria-hidden={true} />
            {t('lowerShort')}
        </span>
    );
}

export function KpiChange({ kpi }: { kpi: Kpi }) {
    const labels = useKpiLabels();
    const change = kpi.meta.percent_change;

    if (change === null) {
        return null;
    }

    return (
        <span
            className={cn(
                'inline-flex items-center gap-0.5 text-xs tabular-nums',
                labels.changeInk(change, kpi.direction),
            )}
        >
            {change > 0 && <ArrowUp className="size-3" aria-hidden={true} />}
            {change < 0 && <ArrowDown className="size-3" aria-hidden={true} />}
            {labels.change(change)}
        </span>
    );
}
