import { useId } from 'react';

type Props<V extends string> = {
    /** The accessible name of the group, such as "Kind". */
    label: string;
    value: V;
    options: { value: V; label: string }[];
    onChange: (value: V) => void;
    /** Posts the choice with a form. */
    name?: string | undefined;
};

// Ported from Enan's Segmented (PEOPLE-B11): a choice between a few values worth seeing together.
// Each segment is a real radio button, so the arrow keys move between them and a form posts the
// chosen one; the capsule under the chosen segment says which it is.
export function Segmented<V extends string>({ label, value, options, onChange, name }: Props<V>) {
    const group = useId();

    return (
        <span
            role="radiogroup"
            aria-label={label}
            className="inline-flex w-fit gap-0.5 justify-self-start rounded-full border bg-bg/50 p-0.5"
        >
            {options.map((option) => (
                <label
                    key={option.value}
                    className="relative flex h-7 cursor-pointer items-center rounded-full px-3 text-sm text-text-muted transition-colors hover:text-text has-checked:bg-text/12 has-checked:font-medium has-checked:text-text has-focus-visible:ring-3 has-focus-visible:ring-ring/50"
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
