import { CheckIcon, ChevronDownIcon, Search } from 'lucide-react';
import { useMemo, useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { cn } from '@/lib/cn';

import { Popover, PopoverContent, PopoverTrigger } from './Popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from './Select';

/**
 * One choice from a fixed list. `label` is what the reader sees (it may carry an icon or a dot);
 * `text` is the plain wording used for search and screen readers.
 */
export type Choice<V extends string = string> = { value: V; label: ReactNode; text: string };

export type ChoiceSelectProps<V extends string> = {
    items: Choice<V>[];
    value: V;
    onChange: (value: V) => void;
    label: string;
    /** Adds a hidden input, so the choice travels in a plain form post. */
    name?: string | undefined;
    /** The trigger's id, for a visible label to point at. */
    id?: string | undefined;
    size?: 'sm' | 'default' | undefined;
    disabled?: boolean | undefined;
};

const SEARCH_THRESHOLD = 10;

// Ported from Enan's ChoiceSelect: the app's one dropdown for picking from a fixed list.
// Lists longer than ten options open a searchable popover so long pickers (like time zones) stay fast.
export function ChoiceSelect<V extends string>({
    items,
    value,
    onChange,
    label,
    name,
    id,
    size,
    disabled,
}: ChoiceSelectProps<V>) {
    if (items.length > SEARCH_THRESHOLD) {
        return (
            <SearchableChoiceSelect
                items={items}
                value={value}
                onChange={onChange}
                label={label}
                name={name}
                id={id}
                size={size}
                disabled={disabled}
            />
        );
    }

    return (
        <>
            {name && <input type="hidden" name={name} value={value} />}
            <Select
                items={items}
                value={value}
                disabled={disabled}
                onValueChange={(next) => next !== null && next !== value && onChange(next)}
            >
                <SelectTrigger id={id} size={size ?? 'default'} aria-label={label}>
                    <SelectValue />
                </SelectTrigger>
                <SelectContent>
                    {items.map((item) => (
                        <SelectItem key={item.value} value={item.value} label={item.text}>
                            {item.label}
                        </SelectItem>
                    ))}
                </SelectContent>
            </Select>
        </>
    );
}

function SearchableChoiceSelect<V extends string>({
    items,
    value,
    onChange,
    label,
    name,
    id,
    size = 'default',
    disabled,
}: ChoiceSelectProps<V>) {
    const common = useTranslations('common');
    const [open, setOpen] = useState(false);
    const [query, setQuery] = useState('');
    const [activeIndex, setActiveIndex] = useState(0);

    const selected = useMemo(() => items.find((item) => item.value === value), [items, value]);
    const filtered = useMemo(() => {
        const needle = query.trim().toLowerCase();

        if (!needle) {
            return items;
        }

        return items.filter((item) => item.text.toLowerCase().includes(needle));
    }, [items, query]);

    const choose = (next: V) => {
        setOpen(false);
        setQuery('');
        if (next !== value) {
            onChange(next);
        }
    };

    return (
        <>
            {name && <input type="hidden" name={name} value={value} />}
            <Popover
                open={open}
                onOpenChange={(next) => {
                    setOpen(next);
                    if (!next) {
                        setQuery('');
                        setActiveIndex(0);
                    }
                }}
            >
                <PopoverTrigger
                    id={id}
                    disabled={disabled}
                    aria-label={label}
                    data-size={size}
                    className={cn(
                        'flex min-h-9 w-full min-w-0 items-center justify-between gap-2 rounded-lg border border-input bg-transparent px-2.5 py-1 text-sm whitespace-nowrap transition-colors outline-none select-none hover:bg-muted/50 focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 disabled:pointer-events-none disabled:cursor-not-allowed disabled:opacity-50 data-[size=sm]:min-h-7 data-[size=sm]:rounded-md data-[size=sm]:px-2 data-[size=sm]:text-xs dark:bg-input/30 dark:hover:bg-input/50',
                    )}
                >
                    <span className="flex min-w-0 flex-1 items-center gap-2 truncate">
                        {selected ? selected.label : value}
                    </span>
                    <ChevronDownIcon className="size-4 shrink-0 text-muted-foreground" aria-hidden={true} />
                </PopoverTrigger>
                <PopoverContent
                    surface="elevated"
                    sideOffset={4}
                    className="field-popup w-(--anchor-width) min-w-[min(18rem,calc(100vw-1rem))] rounded-2xl p-1.5"
                >
                    <div className="relative mb-1.5">
                        <Search
                            className="pointer-events-none absolute start-2.5 top-1/2 size-3.5 -translate-y-1/2 text-text-muted"
                            aria-hidden={true}
                        />
                        <input
                            type="search"
                            value={query}
                            autoFocus
                            placeholder={common('search')}
                            aria-label={common('search')}
                            className="h-8 w-full rounded-lg border border-border/60 bg-bg/60 ps-8 pe-2.5 text-xs text-text placeholder:text-text-faint outline-none focus:border-ring focus:ring-2 focus:ring-ring/40"
                            onChange={(event) => {
                                setQuery(event.target.value);
                                setActiveIndex(0);
                            }}
                            onKeyDown={(event) => {
                                if (event.key === 'ArrowDown') {
                                    event.preventDefault();
                                    setActiveIndex((index) => Math.min(filtered.length - 1, index + 1));
                                } else if (event.key === 'ArrowUp') {
                                    event.preventDefault();
                                    setActiveIndex((index) => Math.max(0, index - 1));
                                } else if (event.key === 'Enter' && filtered[activeIndex]) {
                                    event.preventDefault();
                                    choose(filtered[activeIndex].value);
                                }
                            }}
                        />
                    </div>
                    <div role="listbox" aria-label={label} className="max-h-64 overflow-y-auto">
                        {filtered.length === 0 ? (
                            <p className="px-2.5 py-4 text-center text-xs text-text-muted">{common('noMatches')}</p>
                        ) : (
                            filtered.map((item, index) => {
                                const isSelected = item.value === value;
                                const isActive = index === activeIndex;

                                return (
                                    <button
                                        key={item.value}
                                        type="button"
                                        role="option"
                                        aria-selected={isSelected}
                                        data-highlighted={isActive || undefined}
                                        className={cn(
                                            'press-wash relative flex min-h-11 w-full cursor-pointer items-center gap-2 rounded-xl py-1.5 ps-2.5 pe-8 text-start text-sm outline-none select-none',
                                            isActive ? 'bg-muted text-foreground' : 'hover:bg-muted/70',
                                        )}
                                        onMouseEnter={() => setActiveIndex(index)}
                                        onClick={() => choose(item.value)}
                                    >
                                        <span className="flex min-w-0 flex-1 items-center gap-2 truncate">
                                            {item.label}
                                        </span>
                                        {isSelected && (
                                            <CheckIcon
                                                className="absolute end-2.5 size-4 text-accent"
                                                aria-hidden={true}
                                            />
                                        )}
                                    </button>
                                );
                            })
                        )}
                    </div>
                </PopoverContent>
            </Popover>
        </>
    );
}
