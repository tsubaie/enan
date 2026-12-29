import { ChevronDown, ChevronUp } from 'lucide-react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { CitationChip } from './CitationChip';
import type { CitationRef, ToolActivityStep } from './types';

type Props = {
    steps: ToolActivityStep[];
    onOpenCitation: (citation: CitationRef, trigger: HTMLElement) => void;
    active?: boolean;
};

/** ASST-B06: whisper-quiet collapsible trace summarizing read tools and sources — never raw JSON. */
export function ToolActivityPill({ steps, onOpenCitation, active = false }: Props) {
    const t = useTranslations('assistant');
    const [expanded, setExpanded] = useState(false);

    if (steps.length === 0) {
        return null;
    }

    const uniqueAreas: string[] = [];
    const uniqueRecords = new Map<string, CitationRef>();

    for (const step of steps) {
        if (!uniqueAreas.includes(step.area)) {
            uniqueAreas.push(step.area);
        }
        for (const rec of step.records) {
            if (rec.title) {
                uniqueRecords.set(`${rec.entity_type}:${rec.id}`, rec);
            }
        }
    }

    const areaLabel = (area: string) => {
        try {
            return t(`toolArea_${area}` as never);
        } catch {
            return area;
        }
    };

    const areasText = uniqueAreas.map(areaLabel).join(' · ');
    const sourceCount = uniqueRecords.size;
    const summaryLabel =
        sourceCount > 0
            ? t('toolPillSummary', { areas: areasText, count: sourceCount })
            : t('toolPillAreasOnly', { areas: areasText });

    return (
        <div className={active ? 'mb-1.5' : 'min-w-0 flex-1'}>
            <button
                type="button"
                aria-expanded={expanded}
                onClick={() => setExpanded((prev) => !prev)}
                className="inline-flex min-h-8 max-w-full cursor-pointer items-center gap-1.5 rounded-md text-xs text-text-muted transition-colors pointer-coarse:min-h-11 hover:text-text focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent"
            >
                {active && (
                    <span aria-hidden={true} className="size-1.5 shrink-0 animate-pulse rounded-full bg-accent" />
                )}
                <span className="truncate">{summaryLabel}</span>
                {expanded ? (
                    <ChevronUp className="size-3 shrink-0 opacity-70" aria-hidden={true} />
                ) : (
                    <ChevronDown className="size-3 shrink-0 opacity-70" aria-hidden={true} />
                )}
            </button>

            {expanded && (
                <div className="mt-2 grid gap-2 rounded-xl border border-border/50 bg-text/[0.02] p-3 text-xs text-text-muted">
                    <ul className="grid gap-1.5">
                        {steps.map((step, index) => (
                            <li key={`${step.area}-${index}`} className="flex flex-wrap items-center gap-1.5">
                                <span className="font-medium text-text">{areaLabel(step.area)}</span>
                                {step.records.filter((r) => r.title).length > 0 && (
                                    <span className="flex flex-wrap items-center gap-1.5">
                                        {step.records
                                            .filter((r) => r.title)
                                            .slice(0, 6)
                                            .map((rec) => (
                                                <CitationChip
                                                    key={`${rec.entity_type}:${rec.id}`}
                                                    citation={rec}
                                                    onOpen={onOpenCitation}
                                                />
                                            ))}
                                    </span>
                                )}
                            </li>
                        ))}
                    </ul>
                </div>
            )}
        </div>
    );
}
