import { useState } from 'react';

import { Input } from '@/components/Input';
import { recordField } from '@/components/RecordTitleField';
import { cn } from '@/lib/cn';

type TextValueProps = {
    value: string;
    label: string;
    type?: 'text' | 'email' | 'tel';
    placeholder: string;
    maxLength?: number;
    error?: string | undefined;
    save: (value: string | null) => void;
};

// One line of text edited where it is read: it saves a changed value on leave, and on Enter, which
// keeps the caret where it is so Esc still closes what the field sits in (a popup) and not the record.
export function TextValue({ value, label, type = 'text', placeholder, maxLength = 500, error, save }: TextValueProps) {
    const [draft, setDraft] = useState(value);
    const [seen, setSeen] = useState(value);

    if (seen !== value) {
        setSeen(value);
        setDraft(value);
    }

    const commit = () => {
        const next = draft.trim();

        if (next !== value) {
            save(next || null);
        }
    };

    return (
        <span className="grid min-w-0 gap-0.5">
            <Input
                // The browser sets a phone field left to right even when empty, which turns its placeholder round.
                type={type === 'tel' ? 'text' : type}
                inputMode={type === 'tel' ? 'tel' : undefined}
                // An address or a number reads left to right in either language; the empty field keeps the page's.
                dir={type === 'text' || !draft ? undefined : 'ltr'}
                value={draft}
                maxLength={maxLength}
                aria-label={label}
                aria-invalid={error ? true : undefined}
                placeholder={placeholder}
                className={cn(recordField, 'px-2 rtl:text-right')}
                onChange={(event) => setDraft(event.target.value)}
                onKeyDown={(event) => event.key === 'Enter' && commit()}
                onBlur={commit}
            />
            {error && (
                <span role="alert" className="px-2 text-xs text-danger">
                    {error}
                </span>
            )}
        </span>
    );
}
