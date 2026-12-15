import { Inbox, Plus, SearchX, type LucideIcon } from 'lucide-react';
import { Fragment, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Checkbox } from '@/components/Checkbox';
import { EmptyState } from '@/components/EmptyState';
import { cn } from '@/lib/cn';
import { useCount } from '@/lib/format';

import type { Entity, Group, Selection } from './types';
import { rowMotionClass, useRowMotion } from './use-row-motion';
import { still, useSlide } from './use-slide';

const TILE_SLIDE = 260;
// The cascade's delay stops growing at the eighth row (tokens.css), so that row's rise, or the last
// row's in a shorter list, ends the entrance.
const CASCADE_CAP = 8;
// Only for an entrance that never reports its end: about twice the full cascade (7 steps of
// --step-stagger and a --duration-enter rise).
const CASCADE_FALLBACK_MS = 1300;

// EP-B12: the first rows cascade in once. The attribute is in the first markup, so a server render
// cascades too, and is dropped from the DOM when the entrance is over: React only writes an
// attribute whose value changes, so later renders leave it gone and later rows arrive on their own.
function cascadeOnce(list: HTMLUListElement | null) {
    // React calls a ref with null when the list unmounts, if it was given no cleanup to run instead.
    if (!list) {
        return;
    }

    const done = () => list.removeAttribute('data-cascade');
    const last = list.children[Math.min(list.children.length, CASCADE_CAP) - 1];

    if (still() || !last) {
        done();

        return;
    }

    // A row's own animations bubble here too, so only the last row's rise counts.
    const end = (event: AnimationEvent) => {
        if (event.target === last && event.animationName === 'rise') {
            done();
        }
    };
    const timer = window.setTimeout(done, CASCADE_FALLBACK_MS);

    list.addEventListener('animationend', end);

    return () => {
        list.removeEventListener('animationend', end);
        window.clearTimeout(timer);
    };
}

/** EP-B15: what a module's list says before its first record. */
export type EmptyCopy = {
    icon: LucideIcon;
    /** What a record of the module carries, drawn around the picture. */
    around?: LucideIcon[];
    title: string;
    description: string;
    action: string;
};

type Props<T extends Entity> = {
    items: T[];
    /** The open record's id, so its row reads as current. */
    current: string | null;
    row: (item: T) => ReactNode;
    /** A row's leading control, outside the button that opens it (EP-B20). */
    lead?: (item: T) => ReactNode;
    /** EP-B27: the rows are tiles in a grid, each as tall as its neighbours. */
    tiles?: boolean | undefined;
    /** EP-B46: a row's own controls in its end corner, outside the button that opens it. */
    corner?: ((item: T) => ReactNode) | undefined;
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
    searchEverywhere?: (() => void) | undefined;
    empty?: EmptyCopy | undefined;
};

// EP-B20: a card row is an inset sheet with a 56 px minimum target, and it is one button. The
// button paints nothing of its own on hover (the ghost variant's dark wash included), so the whole
// card changes as one surface; a press washes the card (tokens.css `.press-wash`), and a tile
// presses in (`.press-tile`).
const card =
    'entity-card entity-surface mx-3 mb-2 min-h-14 overflow-hidden rounded-2xl border border-border/60 bg-bg/55 hover:border-accent/35 hover:bg-surface-raised/65 @lg:mx-0 @lg:me-6';
// EP-B27: a tile is the same surface as a card, taller, with its body filling it.
const tile =
    'entity-card entity-surface entity-tile press-tile h-full items-stretch overflow-hidden rounded-[20px] border border-border/60 bg-surface-raised/30 hover:border-accent/40';
const tileOpener =
    'entity-card-open h-auto min-h-11 min-w-0 flex-1 items-stretch justify-start rounded-xl p-4 text-start whitespace-normal hover:bg-transparent aria-expanded:bg-transparent dark:hover:bg-transparent';
const opener =
    'entity-card-open h-auto min-h-14 min-w-0 flex-1 items-center justify-start rounded-none px-4 py-2.5 text-start whitespace-normal hover:bg-transparent aria-expanded:bg-transparent dark:hover:bg-transparent';

export function EntityList<T extends Entity>(props: Props<T>) {
    const { items, current, row, lead, open, selection, tiles, corner } = props;
    const t = useTranslations('common');
    const rows = useRowMotion(items, props.pending ?? false);
    // KPIS-B27: tiles that change places slide there, on both axes of the grid; a tile travels
    // further than a list row, so it takes a little longer.
    const { ref: slide } = useSlide(
        items.map((item) => item.id),
        undefined,
        TILE_SLIDE,
    );

    if (rows.length === 0) {
        return <Empty {...props} />;
    }

    const sizes = groupSizes(items, props.group);
    const headed = new Set<string>();

    return (
        <ul
            ref={cascadeOnce}
            data-cascade=""
            className={
                tiles
                    ? 'entity-grid grid min-w-0 items-stretch gap-3 p-3 @lg:ps-0 @lg:pe-6 @2xl:grid-cols-2 @5xl:grid-cols-3'
                    : 'entity-list min-w-0 pt-1'
            }
        >
            {rows.map(({ item, leaving, entering }) => {
                const group = leaving ? null : (props.group?.(item) ?? null);
                const heads = group !== null && !headed.has(group.key);
                const last =
                    group !== null && items.at(-1) !== undefined && props.group?.(items.at(-1) as T)?.key === group.key;

                if (group) {
                    headed.add(group.key);
                }

                const heading = heads && group && (
                    <GroupHeading group={group} size={props.partial && last ? null : sizes.get(group.key)} />
                );

                if (tiles) {
                    return (
                        <Fragment key={item.id}>
                            {/* EP-B14: in a grid the heading spans every track, beside the tiles it heads. */}
                            {heading && <li className="col-span-full min-w-0">{heading}</li>}
                            <li
                                ref={leaving ? undefined : slide(item.id)}
                                className={cn('min-w-0', rowMotionClass({ leaving, entering }))}
                                inert={leaving}
                                data-group-tail={group ? groupTail(items, props.group, item) : undefined}
                            >
                                <div
                                    className={cn('entity-row group/row relative flex min-w-0 transition-colors', tile)}
                                    data-current={current === item.id ? '' : undefined}
                                >
                                    {selection && (
                                        <Checkbox
                                            className="entity-check absolute start-1 top-1 z-10 shrink-0"
                                            aria-label={t('selectItem', { name: props.name?.(item) ?? '' })}
                                            checked={selection.selected.includes(item.id)}
                                            onCheckedChange={(checked) => selection.toggle(item.id, checked)}
                                        />
                                    )}
                                    <Button
                                        variant="ghost"
                                        data-row-id={leaving ? undefined : item.id}
                                        aria-current={current === item.id ? 'true' : undefined}
                                        className={tileOpener}
                                        onClick={() => open(item.id)}
                                    >
                                        {row(item)}
                                    </Button>
                                    {!selection && corner?.(item)}
                                </div>
                            </li>
                        </Fragment>
                    );
                }

                return (
                    // EP-B12: a row that has left stays for its exit, out of reach of pointer and keyboard.
                    <li key={item.id} className={cn('min-w-0', rowMotionClass({ leaving, entering }))} inert={leaving}>
                        {heading}
                        <div
                            className={cn(
                                'entity-row group/row relative flex min-w-0 items-start transition-colors @3xl:items-center',
                                card,
                            )}
                            data-current={current === item.id ? '' : undefined}
                        >
                            {selection ? (
                                <Checkbox
                                    className="entity-check ms-3 mt-3.5 shrink-0 self-start @3xl:mt-0 @3xl:self-center"
                                    aria-label={t('selectItem', { name: props.name?.(item) ?? '' })}
                                    checked={selection.selected.includes(item.id)}
                                    onCheckedChange={(checked) => selection.toggle(item.id, checked)}
                                />
                            ) : (
                                lead && (
                                    <div className="ms-3 mt-3 flex shrink-0 items-center @3xl:mt-0">{lead(item)}</div>
                                )
                            )}
                            <Button
                                variant="ghost"
                                data-row-id={leaving ? undefined : item.id}
                                aria-current={current === item.id ? 'true' : undefined}
                                className={cn(opener, (selection || lead) && 'ps-2')}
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

// EP-B27: a tile alone on its row spans it: a group of one, and the last tile of an odd group
// where the grid has two columns (`data-group-tail` in tokens.css).
function groupTail<T extends Entity>(items: T[], group: Props<T>['group'], item: T): 'alone' | 'odd' | undefined {
    const key = group?.(item)?.key;
    const members = items.filter((other) => group?.(other)?.key === key);

    if (members.length === 1) {
        return 'alone';
    }

    return members.length % 2 === 1 && members.at(-1) === item ? 'odd' : undefined;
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
                'after:h-px after:flex-1 after:bg-border',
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

// EP-B15: nothing at all says what belongs here and offers the primary action; nothing under the
// view or the search offers the way back to everything (EP-B41).
function Empty<T extends Entity>({ narrowed, create, clear, searchEverywhere, empty }: Props<T>) {
    const t = useTranslations('common');
    if (narrowed && clear) {
        return (
            <EmptyState icon={SearchX} tone="quiet" title={t('noMatches')} description={t('noMatchesDescription')}>
                <div className="flex flex-wrap items-center justify-center gap-2">
                    <Button variant="outline" onClick={clear}>
                        {t('clear')}
                    </Button>
                    {searchEverywhere && (
                        <Button variant="ghost" onClick={searchEverywhere}>
                            {t('globalSearch.everywhere')}
                        </Button>
                    )}
                </div>
            </EmptyState>
        );
    }

    return (
        <EmptyState
            icon={empty?.icon ?? Inbox}
            around={empty?.around}
            title={empty?.title ?? t('empty')}
            description={empty?.description ?? t('emptyDescription')}
        >
            <Button className="h-10 px-4" onClick={create}>
                <Plus aria-hidden={true} />
                {empty?.action ?? t('create')}
            </Button>
        </EmptyState>
    );
}
