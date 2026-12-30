import { useState } from 'react';
import { useFormatter, useTranslations } from 'use-intl';

import { MeterArc, type Tone } from '@/components/Meter';
import { atUtc } from '@/lib/days';

import type { CitationRef, KpiStanding, KpiVisualStatus, ResultsNote, VisualCard } from './types';

type Props = {
    cards: VisualCard[];
    note?: ResultsNote | null | undefined;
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
 * Glance tiles for KPIs only: the KPI's name and its radial MeterArc gauge. Every other record is a
 * link in the text (ASST-B07). The gauge stays as it stood when the answer was given; a line under the
 * name says what it reads now, only when that differs (ASST-B11). Tap a tile for the live record.
 */
export function AssistantVisualCards({ cards, note, onOpenCitation }: Props) {
    const t = useTranslations('assistant');
    const format = useFormatter();
    const [showAll, setShowAll] = useState(false);

    if (cards.length === 0) return null;

    const visible = showAll ? cards : cards.slice(0, DEFAULT_VISIBLE);
    const hiddenCount = cards.length - visible.length;

    const kpiStatusLabel = (status: KpiVisualStatus) => {
        try {
            return t(`kpiStatus_${status}` as never);
        } catch {
            return status;
        }
    };

    const percent = (ratio: number) => format.number(ratio, { style: 'percent', maximumFractionDigits: 0 });
    const reading = ({ status, achievement }: KpiStanding) =>
        achievement === null ? kpiStatusLabel(status) : percent(achievement);

    return (
        <div className="mt-4">
            {note && (
                <p className="mb-2 text-xs text-text-muted">
                    {note.kind === 'current'
                        ? t('resultsCurrent')
                        : t('resultsCaptured', {
                              day: format.dateTime(atUtc(note.day), {
                                  calendar: 'gregory',
                                  timeZone: 'UTC',
                                  dateStyle: 'long',
                              }),
                          })}
                </p>
            )}
            <div className="grid grid-cols-1 gap-2.5 @xl:grid-cols-2">
                {visible.map((card) => {
                    const tone = kpiTone(card.status);
                    const achievementPercent = card.achievement === null ? '—' : percent(card.achievement);
                    const now = card.now && t('resultNow', { result: reading(card.now) });

                    return (
                        <button
                            key={`kpi:${card.id}`}
                            type="button"
                            data-kpi-tone={tone}
                            aria-label={[t('openCitation', { title: card.title }), now].filter(Boolean).join(' · ')}
                            title={kpiStatusLabel(card.status)}
                            onClick={(e) =>
                                onOpenCitation({ entity_type: 'kpi', id: card.id, title: card.title }, e.currentTarget)
                            }
                            className={tileClass}
                        >
                            <span className="min-w-0 flex-1">
                                <span
                                    dir="auto"
                                    className="line-clamp-2 text-sm leading-snug font-medium text-text group-hover:text-accent"
                                >
                                    {card.title}
                                </span>
                                {now && <span className="mt-1 block text-xs text-text-muted">{now}</span>}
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
                })}
            </div>

            {cards.length > DEFAULT_VISIBLE && (
                <button
                    type="button"
                    onClick={() => setShowAll((prev) => !prev)}
                    className="mt-2 cursor-pointer rounded-md px-1 py-1 pointer-coarse:min-h-11 text-xs font-medium text-text-muted transition-colors hover:text-text"
                >
                    {showAll ? t('visualShowLess') : t('visualShowMore', { count: hiddenCount })}
                </button>
            )}
        </div>
    );
}
