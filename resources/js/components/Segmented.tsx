import { useId } from 'react';

import { cn } from '@/lib/cn';

import { useGlide } from './use-glide';

type Props<V extends string> = {
    /** The accessible name of the group, such as "Kind". */
    label: string;
    value: V;
    options: { value: V; label: string }[];
    onChange: (value: V) => void;
    /** Posts the choice with a form. */
    name?: string | undefined;
    /** Where the group sits in its row, when not at the start. */
    className?: string | undefined;
};

// Ported from Enan's Segmented (PEOPLE-B11): a choice between a few values worth seeing together.
// Each segment is a real radio button, so the arrow keys move between them and a form posts the
// chosen one; the capsule under the chosen segment says which it is, and slides to the next one chosen.
export function Segmented<V extends string>({ label, value, options, onChange, name, className }: Props<V>) {
    const group = useId();
    const glide = useGlide<HTMLSpanElement>('label:has(:checked)');

    return (
        <span
            ref={glide.group}
            role="radiogroup"
            aria-label={label}
            className={cn(
                'relative isolate inline-flex w-fit gap-0.5 justify-self-start rounded-full border bg-bg/50 p-0.5',
                className,
            )}
        >
            <span ref={glide.pill} aria-hidden={true} className={cn('glide bg-text/12', !glide.gliding && 'hidden')} />
            {options.map((option) => (
                <label
                    key={option.value}
                    // The hidden copy is in the chosen weight, so choosing a segment widens nothing.
                    data-label={option.label}
                    className={cn(
                        'relative grid h-7 cursor-pointer content-center justify-items-center rounded-full before:invisible before:h-0 before:overflow-hidden before:font-medium before:content-[attr(data-label)] px-3 text-sm whitespace-nowrap text-text-muted transition-colors hover:text-text has-checked:font-medium has-checked:text-text has-focus-visible:ring-3 has-focus-visible:ring-ring/50',
                        !glide.gliding && 'has-checked:bg-text/12',
                    )}
                >
                    <input
                        type="radio"
                        className="sr-only"
                        name={name ?? group}
                        value={option.value}
                        checked={option.value === value}
                        onChange={() => onChange(option.value)}
                    />
                    {option.label}
                </label>
            ))}
        </span>
    );
}
