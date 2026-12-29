import { CheckCircle2, Landmark, ListTodo } from 'lucide-react';
import { useState } from 'react';
import { useLocale, useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import { MeterArc, type Tone } from '@/components/Meter';
import { cn } from '@/lib/cn';

import type { CitationRef, KpiVisualStatus, VisualCard } from './types';

type Props = {
    cards: VisualCard[];
    onOpenCitation: (citation: CitationRef, trigger: HTMLElement) => void;
};

const DEFAULT_VISIBLE = 4;

function kpiTone(status: KpiVisualStatus): Tone {
    switch (status) {
        case 'on_target':
            return 'positive';
        case 'near_target':
        case 'stale':
            return 'caution';
        case 'off_target':
            return 'negative';
        default:
            return 'neutral';
    }
}

const tileClass =
    'entity-card entity-surface entity-tile press-tile group flex h-full cursor-pointer items-center justify-between gap-3 overflow-hidden rounded-2xl border border-border/55 bg-surface-raised/25 px-4 py-3 text-start transition-colors hover:border-accent/40 hover:bg-surface-raised/45 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent';

/**
 * Minimal executive glance tiles: for KPIs, strictly the KPI name and its radial MeterArc gauge—
 * nothing else. Tap any tile to open Enan's full native detail slide-over.
 */
export function AssistantVisualCards({ cards, onOpenCitation }: Props) {
    const t = useTranslations('assistant');
    const locale = useLocale();
    const [showAll, setShowAll] = useState(false);

    if (cards.length === 0) return null;

    const hasPrimaryRecords = cards.some((card) => card.kind !== 'person');
    const filtered = hasPrimaryRecords ? cards.filter((card) => card.kind !== 'person') : cards;
    if (filtered.length === 0) return null;

    const visible = showAll ? filtered : filtered.slice(0, DEFAULT_VISIBLE);
    const hiddenCount = filtered.length - visible.length;

    const kpiStatusLabel = (status: KpiVisualStatus) => {
        try {
            return t(`kpiStatus_${status}` as never);
        } catch {
            return status;
        }
    };

    return (
        <div className="mt-4">
            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                {visible.map((card) => {
                    if (card.kind === 'kpi') {
                        const tone = kpiTone(card.status);
                        const achievementPercent =
                            card.achievement === null
                                ? '—'
                                : new Intl.NumberFormat(locale, {
                                      style: 'percent',
                                      maximumFractionDigits: 0,
                                  }).format(card.achievement);

                        return (
                            <button
                                key={`kpi:${card.id}`}
                                type="button"
                                data-kpi-tone={tone}
                                aria-label={t('openCitation', { title: card.title })}
                                title={kpiStatusLabel(card.status)}
                                onClick={(e) =>
                                    onOpenCitation(
                                        { entity_type: 'kpi', id: card.id, title: card.title },
                                        e.currentTarget,
                                    )
                                }
                                className={tileClass}
                            >
                                <span
                                    dir="auto"
                                    className="line-clamp-2 min-w-0 flex-1 text-sm leading-snug font-medium text-text group-hover:text-accent"
                                >
                                    {card.title}
                                </span>
                                <span className="kpi-dial relative grid size-[52px] shrink-0 place-items-center">
                                    <MeterArc
                                        ratio={card.achievement}
                                        tone={tone}
                                        className="absolute inset-0 translate-y-[3px]"
                                    />
                                    <span className="relative translate-y-[5px] text-[11px] leading-none font-semibold tabular-nums text-text">
                                        {achievementPercent}
                                    </span>
                                </span>
                            </button>
                        );
                    }

                    if (card.kind === 'task') {
                        const sub = card.due_date ?? card.owner ?? card.committee;
                        return (
                            <button
                                key={`task:${card.id}`}
                                type="button"
                                aria-label={t('openCitation', { title: card.title })}
                                onClick={(e) =>
                                    onOpenCitation(
                                        { entity_type: 'task', id: card.id, title: card.title },
                                        e.currentTarget,
                                    )
                                }
                                className={cn(tileClass, 'flex-col items-stretch justify-between gap-2')}
                            >
                                <div className="flex min-w-0 items-center gap-2">
                                    {card.status === 'completed' ? (
                                        <CheckCircle2 className="size-4 shrink-0 text-status-good-ink" aria-hidden />
                                    ) : (
                                        <ListTodo className="size-4 shrink-0 text-accent" aria-hidden />
                                    )}
                                    <span className="truncate text-sm font-medium text-text group-hover:text-accent">
                                        {card.title}
                                    </span>
                                </div>
                                {sub && (
                                    <span
                                        className={cn(
                                            'truncate text-xs text-text-muted tabular-nums',
                                            card.overdue && 'font-medium text-status-bad-ink',
                                        )}
                                    >
                                        {sub}
                                    </span>
                                )}
                            </button>
                        );
                    }

                    if (card.kind === 'committee') {
                        const summary = [
                            t('visualOpenTasks', { count: card.open_tasks }),
                            card.overdue_tasks > 0 ? t('visualOverdueTasks', { count: card.overdue_tasks }) : null,
                        ]
                            .filter(Boolean)
                            .join(' · ');

                        return (
                            <button
                                key={`committee:${card.id}`}
                                type="button"
                                aria-label={t('openCitation', { title: card.title })}
                                onClick={(e) =>
                                    onOpenCitation(
                                        { entity_type: 'committee', id: card.id, title: card.title },
                                        e.currentTarget,
                                    )
                                }
                                className={cn(tileClass, 'flex-col items-stretch justify-between gap-2')}
                            >
                                <div className="flex min-w-0 items-center gap-2">
                                    <Landmark className="size-4 shrink-0 text-accent" aria-hidden />
                                    <span className="truncate text-sm font-medium text-text group-hover:text-accent">
                                        {card.title}
                                    </span>
                                </div>
                                <span className="truncate text-xs text-text-muted tabular-nums">{summary}</span>
                            </button>
                        );
                    }

                    const subtitle = card.role_title || card.organization;
                    return (
                        <button
                            key={`person:${card.id}`}
                            type="button"
                            aria-label={t('openCitation', { title: card.title })}
                            onClick={(e) =>
                                onOpenCitation(
                                    { entity_type: 'person', id: card.id, title: card.title },
                                    e.currentTarget,
                                )
                            }
                            className={tileClass}
                        >
                            <div className="flex min-w-0 items-center gap-2.5">
                                <Avatar name={card.title} hue={card.color_hue} letters={card.initials} size="sm" />
                                <div className="min-w-0 flex-1">
                                    <p className="truncate text-sm font-medium text-text group-hover:text-accent">
                                        {card.title}
                                    </p>
                                    {subtitle && <p className="truncate text-xs text-text-muted">{subtitle}</p>}
                                </div>
                            </div>
                        </button>
                    );
                })}
            </div>

            {filtered.length > DEFAULT_VISIBLE && (
                <button
                    type="button"
                    onClick={() => setShowAll((prev) => !prev)}
                    className="mt-2 cursor-pointer rounded-md px-1 py-1 text-xs font-medium text-text-muted transition-colors hover:text-text"
                >
                    {showAll ? t('visualShowLess') : t('visualShowMore', { count: hiddenCount })}
                </button>
            )}
        </div>
    );
}
