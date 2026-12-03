import type { ReactNode } from 'react';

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

// Ported from Enan's ChoiceSelect: the app's one dropdown for picking from a fixed list. The
// original adds a search box above ten options; that part arrives with the first list that long.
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
