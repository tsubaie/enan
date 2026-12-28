import { CalendarDays, X } from 'lucide-react';
import { Suspense, lazy, useRef, useState } from 'react';
import { useTranslations } from 'use-intl';

import { cn } from '@/lib/cn';
import { usePlainDate } from '@/lib/format';

import { Button } from './Button';
import { Popover, PopoverContent, PopoverTrigger } from './Popover';

export type DatePickerProps = {
    value: string | null;
    onChange: (value: string | null) => void;
    label: string;
    /** Today where the office works, `YYYY-MM-DD`, for the quick picks and the ring on the grid. */
    today: string;
    /** Adds a hidden input, so the day travels in a plain form post. */
    name?: string | undefined;
    /** The trigger's id, for a visible label to point at. */
    id?: string | undefined;
    /** Shows a × at the end of the field while a day is set; picking it reports null. */
    clearable?: boolean | undefined;
    /** A word beside the date that says what its colour means, such as "Overdue". */
    note?: string | undefined;
    tone?: 'danger' | 'accent' | 'muted' | undefined;
    size?: 'sm' | 'default' | undefined;
    className?: string | undefined;
};

const Panel = lazy(() => import('./DatePickerPanel'));

// Ported from Enan's DatePicker: a labelled trigger showing the chosen day, opening quick picks and
// a month grid (loaded on first open).
export function DatePicker({
    value,
    onChange,
    label,
    today,
    name,
    id,
    clearable = false,
    note,
    tone = 'muted',
    size = 'default',
    className,
}: DatePickerProps) {
    const t = useTranslations('common');
    const plainDate = usePlainDate();
    const [open, setOpen] = useState(false);
    const field = useRef<HTMLSpanElement>(null);

    const pick = (day: string) => {
        onChange(day);
        setOpen(false);
    };

    return (
        <Popover open={open} onOpenChange={setOpen}>
            {name && <input type="hidden" name={name} value={value ?? ''} />}
            <span ref={field} className="relative flex min-w-0">
                <PopoverTrigger
                    id={id}
                    aria-label={label}
                    render={
                        <Button
                            variant="outline"
                            size={size === 'sm' ? 'sm' : 'default'}
                            className={cn(
                                // It may be narrower than its words: the date is cut before anything runs under the ×.
                                'w-full min-w-0 shrink justify-start gap-2 rounded-control font-normal',
                                size === 'sm' && 'min-h-7 text-xs',
                                !value && 'text-text-muted',
                                value && tone === 'danger' && 'text-danger',
                                value && tone === 'accent' && 'text-accent',
                                clearable && value && 'pe-9 pointer-coarse:pe-12',
                                className,
                            )}
                        />
                    }
                >
                    <CalendarDays className="size-4 shrink-0" />
                    <span className="truncate">{value ? plainDate(value) : t('noDate')}</span>
                    {value && note && (
                        <span
                            data-date-note={true}
                            className={cn(
                                'shrink-0 text-xs font-medium',
                                tone === 'danger' &&
                                    'rounded-full bg-danger-soft px-2 py-0.5 font-semibold text-danger',
                            )}
                        >
                            {tone !== 'danger' && '· '}
                            {note}
                        </span>
                    )}
                </PopoverTrigger>
                {clearable && value && (
                    <Button
                        variant="ghost"
                        size="icon-xs"
                        aria-label={t('clearDate')}
                        className="absolute inset-y-0 end-1 my-auto text-text-muted pointer-coarse:size-11"
                        onClick={() => {
                            // The × leaves with the value; focus goes back to the field, not the page.
                            field.current?.querySelector('button')?.focus();
                            onChange(null);
                        }}
                    >
                        <X aria-hidden={true} />
                    </Button>
                )}
            </span>
            <PopoverContent
                surface="elevated"
                collisionAvoidance={{ side: 'shift', align: 'shift' }}
                className="field-popup w-[22rem] max-h-[calc(100dvh-1rem)] overflow-y-auto rounded-2xl p-3"
                aria-label={t('pickDate')}
            >
                <Suspense fallback={<div className="h-72" />}>
                    <Panel value={value} today={today} pick={pick} />
                </Suspense>
            </PopoverContent>
        </Popover>
    );
}
