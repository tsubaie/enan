import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Checkbox } from '@/components/Checkbox';
import { cn } from '@/lib/cn';
import { useCount } from '@/lib/format';

import type { Entity, Group, Selection } from './types';
import { rowMotionClass, useRowMotion } from './use-row-motion';

type Props<T extends Entity> = {
    items: T[];
    /** The open record's id, so its row reads as current. */
    current: string | null;
    row: (item: T) => ReactNode;
    /** A row's leading control, outside the button that opens it (EP-B20). */
    lead?: (item: T) => ReactNode;
    /** While rows are being selected, a checkbox takes the leading slot. */
    selection?: Selection | undefined;
    /** What a row's checkbox is named after. */
    name?: (item: T) => string;
    /** EP-B14: the heading each row belongs under. The rows arrive already in group order. */
    group?: ((item: T) => Group | null) | undefined;
    /** More rows are still to be shown, so the last group's size is not known yet. */
    partial?: boolean;
    /** The list is being fetched again, so what arrives next is a new list, not new rows. */
    pending?: boolean;
    /** EP-B15: the view or the search narrowed the list, so an empty one is "no matches". */
    narrowed?: boolean;
    open: (id: string) => void;
    create: () => void;
    clear?: () => void;
};

// EP-B20: a card row is an inset sheet with a 56 px minimum target, and it is one button. The
// button paints nothing of its own on hover or press (the ghost variant's dark wash included), so
// the whole card changes as one surface.
const card =
    'entity-card entity-glass mx-3 mb-2 overflow-hidden rounded-2xl border bg-bg/50 hover:border-accent/40 hover:bg-surface-raised/60 @lg:mx-0 @lg:me-6';
const opener =
    'entity-card-open h-auto min-h-14 min-w-0 flex-1 justify-start rounded-none px-3 py-3.5 text-start whitespace-normal hover:bg-transparent active:bg-transparent aria-expanded:bg-transparent dark:hover:bg-transparent';

export function EntityList<T extends Entity>(props: Props<T>) {
    const { items, current, row, lead, open, selection } = props;
    const t = useTranslations('common');
    const rows = useRowMotion(items, props.pending ?? false);

    if (rows.length === 0) {
        return <Empty {...props} />;
    }

    const sizes = groupSizes(items, props.group);
    const headed = new Set<string>();

    return (
        <ul className="min-w-0 pt-1">
            {rows.map(({ item, leaving, entering }) => {
                const group = leaving ? null : (props.group?.(item) ?? null);
                const heads = group !== null && !headed.has(group.key);
                const last =
                    group !== null && items.at(-1) !== undefined && props.group?.(items.at(-1) as T)?.key === group.key;

                if (group) {
                    headed.add(group.key);
                }

                return (
                    // EP-B12: a row that has left stays for its exit, out of reach of pointer and keyboard.
                    <li key={item.id} className={cn('min-w-0', rowMotionClass({ leaving, entering }))} inert={leaving}>
                        {heads && group && (
                            <GroupHeading group={group} size={props.partial && last ? null : sizes.get(group.key)} />
                        )}
                        <div
                            className={cn(
                                'entity-row group/row relative flex min-w-0 items-center transition-colors',
                                card,
                            )}
                            data-current={current === item.id ? '' : undefined}
                        >
                            {selection ? (
                                <Checkbox
                                    className="entity-check ms-3 shrink-0 self-center"
                                    aria-label={t('selectItem', { name: props.name?.(item) ?? '' })}
                                    checked={selection.selected.includes(item.id)}
                                    onCheckedChange={(checked) => selection.toggle(item.id, checked)}
                                />
                            ) : (
                                lead && <div className="ms-3 flex shrink-0 items-center">{lead(item)}</div>
                            )}
                            <Button
                                variant="ghost"
                                data-row-id={leaving ? undefined : item.id}
                                aria-current={current === item.id ? 'true' : undefined}
                                className={opener}
                                onClick={() => open(item.id)}
                            >
                                {row(item)}
                            </Button>
                        </div>
                    </li>
                );
            })}
        </ul>
    );
}

export function groupSizes<T extends Entity>(items: T[], group: Props<T>['group']): Map<string, number> {
    const sizes = new Map<string, number>();

    for (const item of items) {
        const key = group?.(item)?.key;

        if (key !== undefined) {
            sizes.set(key, (sizes.get(key) ?? 0) + 1);
        }
    }

    return sizes;
}

// Ported from Enan's CardGroupHeading (ADR 0030): in a card list the heading is the structure of
// the list, so it is set to be read, in the tone the group carries. The count takes the tone too:
// what is late is red, what is due today is the accent.
export function GroupCount({ size, tone }: { size: string; tone?: Group['tone'] }) {
    return (
        <span
            className={cn(
                'inline-flex h-5 min-w-5 items-center justify-center rounded-full px-1.5 font-sans text-[11px] leading-none font-medium tracking-normal normal-case tabular-nums',
                tone === 'danger' && 'bg-danger-soft text-danger',
                tone === 'accent' && 'bg-accent-soft text-accent',
                !tone && 'bg-surface-raised text-text-muted',
            )}
        >
            {size}
        </span>
    );
}

function GroupHeading({ group, size }: { group: Group; size: number | null | undefined }) {
    const count = useCount();
    const { tone } = group;

    return (
        <h2
            className={cn(
                'flex items-center gap-2.5 px-4 pt-6 pb-2.5 font-display text-heading leading-none @lg:ps-1',
                tone === 'danger' && 'text-danger',
                tone === 'accent' && 'text-accent',
                !tone && 'text-text',
            )}
        >
            {group.heading}
            {typeof size === 'number' && <GroupCount size={count(size)} tone={tone} />}
        </h2>
    );
}

// EP-B15: nothing at all offers the primary action; nothing under the view or the search offers
// the way back to everything (EP-B41).
function Empty<T extends Entity>({ narrowed, create, clear }: Props<T>) {
    const t = useTranslations('common');

    return (
        <div className="grid justify-items-start gap-3 px-4 py-10 min-[32rem]:ps-0">
            <p className="text-nav">{t(narrowed ? 'noMatches' : 'empty')}</p>
            <p className="text-sm text-text-muted">{t(narrowed ? 'noMatchesDescription' : 'emptyDescription')}</p>
            {narrowed && clear ? (
                <Button variant="outline" onClick={clear}>
                    {t('clear')}
                </Button>
            ) : (
                <Button onClick={create}>{t('create')}</Button>
            )}
        </div>
    );
}
