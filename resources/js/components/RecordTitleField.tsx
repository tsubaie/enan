import { useState } from 'react';

import { cn } from '@/lib/cn';

import { Textarea } from './Textarea';

export const recordTitle = 'font-display text-title leading-snug font-semibold';

type Props = {
    value: string;
    /** The accessible name, such as "Task title". */
    label: string;
    /** What the field says while it is empty. */
    required: string;
    save: (value: string) => void;
    className?: string;
};

// Ported from Enan's RecordTitleField: the record's name is its heading and the place it is
// edited, both at once. It wraps instead of scrolling, Enter commits, and it saves a trimmed,
// changed, non-empty name on leave. The draft is re-based whenever the saved name changes.
export function RecordTitleField({ value, label, required, save, className }: Props) {
    const [draft, setDraft] = useState(value);
    const [seen, setSeen] = useState(value);

    if (seen !== value) {
        setSeen(value);
        setDraft(value);
    }

    const empty = draft.trim() === '';

    return (
        <div className="grid gap-1">
            <h2 tabIndex={-1} className="min-w-0 rounded-md outline-none">
                <Textarea
                    required={true}
                    rows={1}
                    maxLength={500}
                    dir="auto"
                    aria-label={label}
                    aria-invalid={empty}
                    value={draft}
                    className={cn(
                        'plaintext min-h-0 resize-none rounded-md border-transparent bg-transparent px-2 py-1 hover:border-border md:text-title dark:bg-transparent',
                        recordTitle,
                        className,
                    )}
                    onChange={(event) => setDraft(event.target.value)}
                    onKeyDown={(event) => {
                        if (event.key === 'Enter') {
                            event.preventDefault();
                            event.currentTarget.blur();
                        }
                    }}
                    onBlur={(event) => {
                        const next = event.target.value.trim();

                        if (next && next !== value) {
                            save(next);
                        }
                    }}
                />
            </h2>
            {empty && (
                <span role="alert" className="px-2 text-xs text-danger">
                    {required}
                </span>
            )}
        </div>
    );
}
