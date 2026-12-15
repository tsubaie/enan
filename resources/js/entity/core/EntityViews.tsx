import { ChevronDown } from 'lucide-react';
import { Fragment } from 'react';

import { Button } from '@/components/Button';
import { CountCircle } from '@/components/CountCircle';
import { cn } from '@/lib/cn';
import { useCount } from '@/lib/format';

import type { View } from './types';

type Props = {
    views: View[];
    counts: Record<string, number>;
    current: string;
    choose: (view: string) => void;
};

// Ported from Enan's EntityViews: every view with its count, in the rows the main menu uses, so
// the two navigations read as one family.
export function EntityViews({ views, counts, current, choose }: Props) {
    const count = useCount();

    return (
        <div className="grid grid-cols-1 gap-0.5">
            {views.map((view, index) => {
                const active = current === view.id;
                const Icon = view.icon;
                const total = counts[view.id] ?? 0;
                const tone = total > 0 ? view.tone : undefined;
                const prev = views[index - 1];
                const heading = view.section && view.section !== prev?.section ? view.section : null;

                return (
                    <Fragment key={view.id}>
                        {heading ? (
                            <p
                                className={cn(
                                    'px-3 pb-1 text-[11px] font-medium text-text-muted/60',
                                    index > 0 ? 'mt-2.5 border-t border-border/50 pt-3' : 'pt-1',
                                )}
                            >
                                {heading}
                            </p>
                        ) : (
                            view.separated && <hr className="mx-3 my-1.5 border-border" />
                        )}
                        <Button
                            variant="ghost"
                            aria-pressed={active}
                            className={cn(
                                'h-9 w-full justify-start gap-2.5 rounded-xl px-3 text-meta font-normal motion-safe:duration-150 text-text-muted hover:bg-[var(--nav-hover)] hover:text-text rtl:text-sm',
                                active && 'bg-text/[0.06] text-accent hover:bg-text/[0.08] hover:text-accent',
                            )}
                            onClick={() => choose(view.id)}
                        >
                            {Icon && (
                                <Icon
                                    className={cn(
                                        'size-4 shrink-0',
                                        active && 'text-accent',
                                        tone === 'danger' && 'text-danger',
                                        tone === 'positive' && 'text-status-good-ink',
                                        tone === 'caution' && 'text-status-warn-ink',
                                    )}
                                    strokeWidth={1.75}
                                    aria-hidden={true}
                                />
                            )}
                            <span className="min-w-0 flex-1 truncate text-start">{view.label}</span>
                            <CountCircle
                                key={total}
                                current={active}
                                tone={tone}
                                className={cn(!tone && 'bg-text/[0.06]', !tone && total === 0 && 'bg-transparent')}
                            >
                                {count(total)}
                            </CountCircle>
                        </Button>
                    </Fragment>
                );
            })}
        </div>
    );
}

type SummaryProps = Pick<Props, 'views' | 'counts' | 'current'> & { open: () => void };

// Ported from Enan's toolbar summary (EP-B35, EP-B40): where there is no rail, the current view and
// its count sit beside the page title, and are the way into the sheet that lists every view.
export function EntityViewSummary({ views, counts, current, open }: SummaryProps) {
    const count = useCount();

    return (
        <Button
            variant="ghost"
            size="sm"
            className="h-7 min-w-0 shrink justify-start gap-1.5 px-1.5 text-sm font-normal text-text-muted"
            onClick={open}
        >
            <span className="truncate">{views.find((view) => view.id === current)?.label}</span>
            <span className="tabular-nums">{count(counts[current] ?? 0)}</span>
            <ChevronDown aria-hidden={true} className="size-3.5 opacity-70" />
        </Button>
    );
}
