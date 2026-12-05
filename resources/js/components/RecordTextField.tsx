import { useState } from 'react';

import { cn } from '@/lib/cn';

import { recordField } from './RecordTitleField';
import { Textarea } from './Textarea';

type Props = {
    value: string;
    /** The accessible name, such as "Description". */
    label: string;
    /** What the empty field invites, such as "Add a description…". */
    placeholder: string;
    save: (value: string | null) => void;
};

// A record's long text, such as a description. Like the title it reads as text and takes a field's
// outline on contact, grows with what is written, and saves on leave. The draft is re-based
// whenever the saved text changes.
export function RecordTextField({ value, label, placeholder, save }: Props) {
    const [draft, setDraft] = useState(value);
    const [seen, setSeen] = useState(value);

    if (seen !== value) {
        setSeen(value);
        setDraft(value);
    }

    return (
        <Textarea
            rows={2}
            maxLength={50000}
            aria-label={label}
            placeholder={placeholder}
            value={draft}
            className={cn(recordField, 'min-h-9 resize-none px-2 leading-relaxed')}
            onChange={(event) => setDraft(event.target.value)}
            onBlur={(event) => {
                const next = event.target.value.trim();

                if (next !== value) {
                    save(next || null);
                }
            }}
        />
    );
}
