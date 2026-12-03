import { CirclePlus, Plus, SlidersHorizontal, X } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { ChoiceSelect } from '@/components/ChoiceSelect';
import { cn } from '@/lib/cn';

import { EntitySearch } from './EntitySearch';
import type { ListState, SortOption } from './types';

type Props = {
    state: ListState;
    searchLabel: string;
    sorts: SortOption[];
    /** A record is open over the end of the list (EP-B34). */
    covered: boolean;
    change: (patch: Partial<ListState>) => void;
    clear: () => void;
    create: () => void;
    openFilters: () => void;
};

/** EP-B33: a sort reorders the list and never shortens it, so it is not among these. */
export function narrowed(state: ListState): boolean {
    return state.q !== '' || state.view !== 'all';
}

// Ported from Enan's EntityToolbar. From 1024 px the bar carries search, the sort and Clear, and
// Create sits at the head of the views rail. Below that it is one row: search, Filter, which opens
// the views and the sort as a sheet, and a round Create (EP-B32).
export function EntityToolbar({ state, searchLabel, sorts, covered, change, clear, create, openFilters }: Props) {
    const t = useTranslations('common');

    return (
        <div className="entity-toolbar sticky top-0 z-10 flex min-w-0 items-center gap-2 border-b bg-surface px-3 py-2 lg:py-4 lg:ps-0 lg:pe-6">
            <div className="flex min-w-0 flex-1">
                <EntitySearch query={state.q} label={searchLabel} search={(q) => change({ q })} />
            </div>
            {!covered && sorts.length > 0 && (
                <div className="max-w-44 min-w-0 max-lg:hidden">
                    <EntitySort state={state} sorts={sorts} change={change} />
                </div>
            )}
            <Button
                variant="outline"
                className="shrink-0 rounded-full px-2.5 lg:hidden"
                aria-label={t('filter')}
                onClick={openFilters}
            >
                <SlidersHorizontal aria-hidden={true} />
            </Button>
            {!covered && (
                <Button
                    variant="ghost"
                    size="icon"
                    className={cn('shrink-0 max-lg:hidden', !narrowed(state) && 'invisible')}
                    aria-label={t('clear')}
                    title={t('clear')}
                    onClick={clear}
                >
                    <X aria-hidden={true} />
                </Button>
            )}
            <Button
                size="icon"
                className="shrink-0 lg:hidden"
                aria-label={t('create')}
                title={t('create')}
                onClick={create}
            >
                <Plus className="size-5" strokeWidth={2.25} aria-hidden={true} />
            </Button>
        </div>
    );
}

/** The list's order: in the bar from 1024 px, and in the filter sheet below it. */
export function EntitySort({ state, sorts, change }: Pick<Props, 'state' | 'sorts' | 'change'>) {
    const t = useTranslations('common');

    return (
        <ChoiceSelect
            label={t('sort')}
            value={state.sort}
            items={sorts.map((option) => ({ value: option.id, text: option.label, label: option.label }))}
            onChange={(sort) => change({ sort })}
        />
    );
}

/** EP-B22: the primary action at the head of the views rail. */
export function RailCreate({ create }: { create: () => void }) {
    const t = useTranslations('common');

    return (
        <Button className="mb-2 w-full" onClick={create}>
            <CirclePlus className="size-5" strokeWidth={2.25} aria-hidden={true} />
            {t('create')}
        </Button>
    );
}
