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

const toneInk = { danger: 'text-danger', accent: 'text-accent' };

// Ported from Enan's EntityViews: every view with its count, in the rows the main menu uses, so
// the two navigations read as one family.
export function EntityViews({ views, counts, current, choose }: Props) {
    const count = useCount();

    return (
        <div className="grid gap-0.5">
            {views.map((view) => {
                const active = current === view.id;
                const Icon = view.icon;

                return (
                    <Fragment key={view.id}>
                        {view.separated && <hr className="mx-3 my-1.5 border-border" />}
                        <Button
                            variant="ghost"
                            aria-pressed={active}
                            className={cn(
                                'h-9 w-full justify-start gap-2.5 rounded-lg px-3 text-meta font-light text-text-muted hover:bg-[var(--nav-hover)] hover:text-text rtl:text-sm',
                                active && 'bg-[var(--nav-selected)] text-text hover:bg-[var(--nav-selected)]',
                            )}
                            onClick={() => choose(view.id)}
                        >
                            {Icon && (
                                <Icon
                                    className={cn('size-4 shrink-0', active && 'text-accent')}
                                    strokeWidth={1.75}
                                    aria-hidden={true}
                                />
                            )}
                            <span className="min-w-0 flex-1 truncate text-start">{view.label}</span>
                            <CountCircle key={counts[view.id] ?? 0} current={active}>
                                {count(counts[view.id] ?? 0)}
                            </CountCircle>
                        </Button>
                    </Fragment>
                );
            })}
        </div>
    );
}

// EP-B35: the featured views as a strip of counts, each a shortcut to its view. It is what a
// surface without a rail gets instead of one, so the page shows it only where the rail is not.
// Narrow, the readings are one scrolling line, so the strip costs a single row of a phone.
export function EntityStats({ views, counts, current, choose }: Props) {
    const count = useCount();
    const featured = views
        .filter((view) => view.featured !== undefined)
        .sort((a, b) => (a.featured ?? 0) - (b.featured ?? 0));

    if (featured.length === 0) {
        return null;
    }

    return (
        <div
            data-entity-stats={true}
            className="grid snap-x scroll-px-3 auto-cols-max grid-flow-col gap-2 overflow-x-auto border-b px-3 py-2"
        >
            {featured.map((view) => {
                const Icon = view.icon;
                const value = counts[view.id] ?? 0;
                const active = current === view.id;

                return (
                    <Button
                        key={view.id}
                        variant="ghost"
                        aria-pressed={active}
                        className={cn(
                            'h-auto min-w-0 shrink-0 snap-start items-center gap-2 rounded-lg px-2.5 py-1.5 text-start',
                            active ? 'bg-surface-raised hover:bg-surface-raised' : 'hover:bg-surface-raised/60',
                        )}
                        onClick={() => choose(view.id)}
                    >
                        <span className="flex min-w-0 items-center gap-1.5 text-xs text-text-muted">
                            {Icon && <Icon className="size-3.5 shrink-0 opacity-70" aria-hidden={true} />}
                            <span className="truncate">{view.label}</span>
                        </span>
                        <span
                            key={value}
                            className={cn(
                                'count-tick font-display text-lg leading-none tabular-nums',
                                value === 0 && 'text-text-muted',
                                value > 0 && view.tone && toneInk[view.tone],
                            )}
                        >
                            {count(value)}
                        </span>
                    </Button>
                );
            })}
        </div>
    );
}
