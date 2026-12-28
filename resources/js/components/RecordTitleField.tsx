import { useState } from 'react';

import { cn } from '@/lib/cn';

import { Textarea } from './Textarea';

export const recordTitle = 'font-display text-[1.625rem] leading-tight font-semibold tracking-tight md:text-[1.625rem]';

/**
 * EP-B51: text on a record that is edited where it is read. No box at rest; a fill under the
 * pointer and a deeper one in focus say it is a field, without waiting for a hover to find out.
 */
export const recordField =
    'plaintext rounded-area border-transparent bg-transparent transition-colors hover:bg-text/5 focus-visible:bg-text/8 dark:bg-transparent dark:hover:bg-text/5 dark:focus-visible:bg-text/8';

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
                    aria-label={label}
                    aria-invalid={empty}
                    value={draft}
                    className={cn(recordField, 'min-h-0 resize-none px-2 py-1', recordTitle, className)}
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
