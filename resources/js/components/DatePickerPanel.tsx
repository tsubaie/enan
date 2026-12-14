import { ChevronLeft, ChevronRight } from 'lucide-react';
import { useEffect, useRef, useState, type KeyboardEvent } from 'react';
import { useFormatter, useTranslations } from 'use-intl';

import {
    WEEKDAY_SAMPLE,
    addMonths,
    endOfWeek,
    firstOfMonth,
    monthGrid,
    monthOf,
    startOfNextWeek,
} from '@/lib/calendar';
import { cn } from '@/lib/cn';
import { addDays, atUtc, weekdayOf } from '@/lib/days';
import { useCount, usePlainDate } from '@/lib/format';

import { Button } from './Button';

export type PanelProps = {
    value: string | null;
    today: string;
    pick: (day: string) => void;
};

// Ported from Enan's DatePickerPanel: the body of the date picker, loaded when the popover first
// opens: quick picks above a Sunday-first month grid showing only the month's own days.
export default function DatePickerPanel({ value, today, pick }: PanelProps) {
    return (
        <>
            <QuickPicks today={today} value={value} pick={pick} />
            <MonthGrid initial={value ?? today} value={value} today={today} pick={pick} />
        </>
    );
}

function QuickPicks({ today, value, pick }: PanelProps) {
    const t = useTranslations('common');
    const options: { key: 'today' | 'tomorrow' | 'endOfWeek' | 'nextWeek'; day: string }[] = [
        { key: 'today', day: today },
        { key: 'tomorrow', day: addDays(today, 1) },
        { key: 'endOfWeek', day: endOfWeek(today) },
        { key: 'nextWeek', day: startOfNextWeek(today) },
    ];

    return (
        <div className="mb-2 grid grid-cols-2 gap-2 border-b pb-3">
            {options.map((option) => (
                <Button
                    key={option.key}
                    size="sm"
                    variant={value === option.day ? 'secondary' : 'outline'}
                    aria-pressed={value === option.day}
                    className="h-10 rounded-xl px-2 text-sm aria-pressed:border-accent aria-pressed:bg-accent-soft aria-pressed:text-accent pointer-coarse:h-11"
                    onClick={() => pick(option.day)}
                >
                    {t(option.key)}
                </Button>
            ))}
        </div>
    );
}

function MonthHeader({ month, setMonth }: { month: string; setMonth: (month: string) => void }) {
    const t = useTranslations('common');
    const format = useFormatter();

    return (
        <div className="mb-1 flex items-center justify-between">
            <Button
                size="icon-sm"
                variant="ghost"
                className="size-10 pointer-coarse:size-11"
                aria-label={t('previousMonth')}
                onClick={() => setMonth(addMonths(month, -1))}
            >
                <ChevronLeft className="size-4 rtl:rotate-180" />
            </Button>
            <span aria-live="polite" className="text-base font-semibold">
                {format.dateTime(atUtc(firstOfMonth(month)), {
                    month: 'long',
                    year: 'numeric',
                    calendar: 'gregory',
                    timeZone: 'UTC',
                })}
            </span>
            <Button
                size="icon-sm"
                variant="ghost"
                className="size-10 pointer-coarse:size-11"
                aria-label={t('nextMonth')}
                onClick={() => setMonth(addMonths(month, 1))}
            >
                <ChevronRight className="size-4 rtl:rotate-180" />
            </Button>
        </div>
    );
}

function MonthGrid({ initial, value, today, pick }: PanelProps & { initial: string }) {
    const format = useFormatter();
    const count = useCount();
    const plainDate = usePlainDate();
    const [cursor, setCursor] = useState(initial);
    const month = monthOf(cursor);
    const current = useRef<HTMLDivElement>(null);
    const focusDay = useRef(true);

    useEffect(() => {
        if (focusDay.current) current.current?.querySelector<HTMLButtonElement>('button[tabindex="0"]')?.focus();
        focusDay.current = false;
    }, [cursor]);

    function navigate(event: KeyboardEvent<HTMLButtonElement>, day: string) {
        const forward = event.currentTarget.closest('[dir]')?.getAttribute('dir') === 'rtl' ? -1 : 1;
        const weekday = weekdayOf(day) % 7;
        const offsets: Record<string, number> = {
            ArrowLeft: -forward,
            ArrowRight: forward,
            ArrowUp: -7,
            ArrowDown: 7,
            Home: -weekday,
            End: 6 - weekday,
        };
        const offset = offsets[event.key];
        if (offset === undefined) return;
        event.preventDefault();
        event.stopPropagation();
        if (offset === 0) return;
        focusDay.current = true;
        setCursor(addDays(day, offset));
    }

    return (
        <div ref={current} className="grid gap-1">
            <MonthHeader
                month={month}
                setMonth={(next) => setCursor(next === monthOf(initial) ? initial : firstOfMonth(next))}
            />
            <div className="grid grid-cols-7 pb-1 text-center text-xs font-medium text-text-muted">
                {WEEKDAY_SAMPLE.map((day) => (
                    <span key={day} aria-hidden={true}>
                        {format.dateTime(atUtc(day), { weekday: 'short', timeZone: 'UTC' })}
                    </span>
                ))}
            </div>
            {monthGrid(month).map((row) => (
                <div key={row[0]?.key} className="grid grid-cols-7 gap-y-0.5">
                    {row.map((cell) =>
                        cell.day ? (
                            <Button
                                key={cell.key}
                                size="icon-sm"
                                variant="ghost"
                                tabIndex={cell.day === cursor ? 0 : -1}
                                onKeyDown={(event) => cell.day && navigate(event, cell.day)}
                                aria-current={cell.day === today ? 'date' : undefined}
                                aria-label={plainDate(cell.day)}
                                aria-pressed={cell.day === value}
                                className={cn(
                                    'mx-auto size-10 max-w-full min-h-0 rounded-xl p-0 text-sm font-medium text-text tabular-nums pointer-coarse:h-11 pointer-coarse:w-11 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-accent',
                                    cell.day === today &&
                                        cell.day !== value &&
                                        'text-accent ring-1 ring-accent/70 ring-inset',
                                    cell.day === value &&
                                        'bg-accent text-on-accent hover:bg-accent hover:text-on-accent dark:hover:bg-accent',
                                )}
                                onClick={() => pick(cell.day ?? '')}
                            >
                                {count(Number(cell.day.slice(8)))}
                            </Button>
                        ) : (
                            <span key={cell.key} />
                        ),
                    )}
                </div>
            ))}
        </div>
    );
}
