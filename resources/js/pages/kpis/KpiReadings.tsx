import { Form } from '@inertiajs/react';
import { ChevronRight, CirclePlus, Trash2 } from 'lucide-react';
import { useId, useRef, useState, type ComponentProps } from 'react';
import { flushSync } from 'react-dom';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { DatePicker } from '@/components/DatePicker';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { useAction } from '@/entity/adapter/useAction';
import { cn } from '@/lib/cn';
import { usePlainDate } from '@/lib/format';

import { useKpiLabels } from './labels';
import { periodOf, shiftPeriod } from './periods';
import type { KpiRecord, Reading, Unit } from './types';

type Props = { kpi: KpiRecord; today: string; editable: boolean };

// Ported from Enan's KpiReadings (KPIS-B09): the reading history, newest first, folded away under
// its heading as the targets and the definition are. The button a reading is added with stays in
// view beside the heading, since adding is what the part is opened for.
export function KpiReadings({ kpi, today, editable }: Props) {
    const t = useTranslations('kpis');
    const common = useTranslations('common');
    const act = useAction('kpis');
    const heading = useId();
    const [open, setOpen] = useState(false);
    const [adding, setAdding] = useState(false);
    const [failed, setFailed] = useState(false);
    const write = (run: Promise<void>) => {
        setFailed(false);
        run.catch(() => setFailed(true));
    };

    return (
        <section aria-labelledby={heading} className="@container grid min-w-0 gap-2">
            <div className="flex min-h-8 items-center justify-between gap-2">
                <h3 id={heading} className="m-0">
                    <button
                        type="button"
                        aria-expanded={open}
                        className="flex min-h-8 cursor-pointer items-center gap-1.5 rounded-lg px-2 text-sm font-medium outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
                        onClick={() => setOpen(!open)}
                    >
                        <ChevronRight
                            className={cn(
                                'size-3.5 shrink-0 transition-[rotate] motion-reduce:transition-none',
                                open ? 'rotate-90' : 'rtl:rotate-180',
                            )}
                            aria-hidden={true}
                        />
                        {t('readings')}
                        {kpi.readings.length > 0 && (
                            <span className="rounded-full bg-text/8 px-1.5 py-px text-[0.6875rem] font-medium text-text-muted tabular-nums">
                                {kpi.readings.length}
                            </span>
                        )}
                    </button>
                </h3>
                {editable && !adding && (
                    <Button variant="ghost" size="sm" onClick={() => setAdding(true)}>
                        <CirclePlus className="size-4" aria-hidden={true} />
                        {t('addReadingOpen')}
                    </Button>
                )}
            </div>
            {adding && <ReadingForm kpi={kpi} today={today} close={() => setAdding(false)} />}
            <div role="status" className="empty:hidden">
                {failed && <ErrorPanel>{common('error')}</ErrorPanel>}
            </div>
            {open && kpi.readings.length === 0 && <p className="px-2 text-sm text-text-muted">{t('noReadings')}</p>}
            {open && kpi.readings.length > 0 && (
                <table className="w-full text-sm">
                    <caption className="sr-only">{t('readingsCaption', { name: kpi.name })}</caption>
                    <thead className="text-xs text-text-muted">
                        <tr>
                            <th scope="col" className="px-2 py-2 text-start font-normal">
                                {t('date')}
                            </th>
                            <th scope="col" className="px-2 py-2 text-end font-normal">
                                {t('reading')}
                            </th>
                            <th scope="col" className="px-2 py-2 text-start font-normal">
                                {t('note')}
                            </th>
                            {editable && (
                                <th scope="col" className="sr-only">
                                    {common('delete')}
                                </th>
                            )}
                        </tr>
                    </thead>
                    <tbody>
                        {kpi.readings.map((reading) => (
                            <ReadingRow
                                // A save re-bases the note field, which is not controlled.
                                key={`${reading.id}-${reading.revision}`}
                                kpi={kpi}
                                reading={reading}
                                editable={editable}
                                // KPIS-B09: a note is corrected in place, under the reading's own revision.
                                note={(note) =>
                                    write(
                                        act('patch', `/kpis/${kpi.id}/readings/${reading.id}`, {
                                            revision: reading.revision,
                                            note,
                                        }),
                                    )
                                }
                                remove={() => write(act('delete', `/kpis/${kpi.id}/readings/${reading.id}`))}
                            />
                        ))}
                    </tbody>
                </table>
            )}
        </section>
    );
}

type RowProps = {
    kpi: KpiRecord;
    reading: Reading;
    editable: boolean;
    note: (note: string | null) => void;
    remove: () => void;
};

function ReadingRow({ kpi, reading, editable, note, remove }: RowProps) {
    const t = useTranslations('kpis');
    const labels = useKpiLabels();
    const date = usePlainDate();

    return (
        <tr className="hover-reveal border-t">
            <td className="px-2 py-2 whitespace-nowrap">
                <time dateTime={reading.reading_date}>{date(reading.reading_date)}</time>
                {reading.future && (
                    <span className="ms-2 rounded-full bg-surface-raised px-1.5 py-0.5 text-xs text-text-muted">
                        {t('futureReading')}
                    </span>
                )}
            </td>
            <td className="px-2 py-2 text-end whitespace-nowrap tabular-nums">
                {labels.value(reading.value, kpi.unit)}
            </td>
            <td className="px-2 py-2">
                {editable ? (
                    <span className="property-quiet">
                        <Input
                            aria-label={t('note')}
                            autoComplete="off"
                            maxLength={2000}
                            defaultValue={reading.note ?? ''}
                            onBlur={(event) => {
                                const next = event.target.value.trim();

                                if (next !== (reading.note ?? '')) {
                                    note(next || null);
                                }
                            }}
                        />
                    </span>
                ) : (
                    <span dir="auto" className="text-text-muted">
                        {reading.note}
                    </span>
                )}
            </td>
            {editable && (
                <td className="px-2 py-2 text-end">
                    <span className="hover-reveal-target">
                        <Button
                            variant="ghost"
                            size="sm"
                            aria-label={t('deleteReading', { date: date(reading.reading_date) })}
                            onClick={remove}
                        >
                            <Trash2 className="size-4" aria-hidden={true} />
                        </Button>
                    </span>
                </td>
            )}
        </tr>
    );
}

function ReadingForm({ kpi, today, close }: { kpi: KpiRecord; today: string; close: () => void }) {
    const t = useTranslations('kpis');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    const date = usePlainDate();
    const form = useRef<HTMLDivElement>(null);
    const [day, setDay] = useState(today);
    const [value, setValue] = useState('');
    // KPIS-I01: the reader has seen that the date has a reading and asked for this one in its place.
    const [overwrite, setOverwrite] = useState(false);

    return (
        <div ref={form} className="grid gap-3 rounded-xl border px-3 py-3">
            <Form
                action={`/kpis/${kpi.id}/readings`}
                method="post"
                className="grid items-end gap-3 @md:grid-cols-[auto_7rem_minmax(0,1fr)_auto_auto]"
                options={{ preserveScroll: true, preserveState: true }}
                onSuccess={close}
            >
                {({ errors: failed, processing }) => {
                    const clash = failed.reading_date === 'duplicate';

                    return (
                        <>
                            <Field label={t('date')}>
                                {(control) => (
                                    <DatePicker
                                        {...control}
                                        name="reading_date"
                                        label={t('date')}
                                        value={day}
                                        today={today}
                                        onChange={(next) => {
                                            setDay(next ?? today);
                                            setOverwrite(false);
                                        }}
                                    />
                                )}
                            </Field>
                            <Field label={t('reading')} error={failed.value ? errors('validation_failed') : undefined}>
                                {(control) => (
                                    <AmountInput
                                        {...control}
                                        name="value"
                                        unit={kpi.unit}
                                        required={true}
                                        value={value}
                                        onChange={(event) => setValue(event.target.value)}
                                    />
                                )}
                            </Field>
                            <Field label={t('note')}>
                                {(control) => <Input {...control} name="note" autoComplete="off" maxLength={2000} />}
                            </Field>
                            {overwrite && <input type="hidden" name="overwrite" value="true" />}
                            <Button type="submit" disabled={processing}>
                                {processing ? common('saving') : t('addReading')}
                            </Button>
                            <Button variant="ghost" onClick={close}>
                                {common('cancel')}
                            </Button>
                            <div role="status" className="col-span-full empty:hidden">
                                {clash && (
                                    <p className="flex flex-wrap items-center gap-3 rounded-lg bg-warning-soft px-3 py-2 text-sm text-warning">
                                        {t('duplicateReading', { date: date(day) })}
                                        <Button
                                            variant="outline"
                                            size="sm"
                                            onClick={() => {
                                                // The field must be in the form before the form is read.
                                                flushSync(() => setOverwrite(true));
                                                form.current?.querySelector('form')?.requestSubmit();
                                            }}
                                        >
                                            {t('overwriteReading')}
                                        </Button>
                                    </p>
                                )}
                                {!clash && Object.keys(failed).some((field) => field !== 'value') && (
                                    <ErrorPanel>{common('error')}</ErrorPanel>
                                )}
                            </div>
                        </>
                    );
                }}
            </Form>
            <TargetDelta kpi={kpi} day={day} value={value} />
            <TrailingStrip kpi={kpi} day={day} />
        </div>
    );
}

// Ported from Enan's AmountInput: a figure is typed left to right in either language, with its
// unit's mark beside it.
export function AmountInput({
    unit,
    className,
    ...props
}: Omit<ComponentProps<typeof Input>, 'dir' | 'inputMode'> & { unit: Unit }) {
    const symbol = useKpiLabels().symbol(unit);

    return (
        <span dir="ltr" className={cn('relative flex min-w-0 items-center', className)}>
            <Input
                {...props}
                dir="ltr"
                inputMode="decimal"
                autoComplete="off"
                className={cn('text-start tabular-nums', symbol && 'pe-9')}
            />
            {symbol && (
                <span
                    aria-hidden={true}
                    className="pointer-events-none absolute end-2.5 text-sm font-light text-text-muted"
                >
                    {symbol}
                </span>
            )}
        </span>
    );
}

const TRAILING = 3;

// KPIS-B09: the three periods before the one being read, so a figure is typed beside what it follows.
function TrailingStrip({ kpi, day }: { kpi: KpiRecord; day: string }) {
    const t = useTranslations('kpis');
    const labels = useKpiLabels();
    const at = periodOf(day, kpi.frequency);
    const periods = Array.from({ length: TRAILING }, (_, index) =>
        shiftPeriod(at, index - TRAILING, kpi.frequency),
    ).map((period) => {
        // The readings arrive newest first, so the first one found in a period is its figure.
        const reading = kpi.readings.find((row) => {
            const of = periodOf(row.reading_date, kpi.frequency);

            return of.year === period.year && of.period === period.period;
        });

        return { period, value: reading?.value ?? null };
    });
    const top = Math.max(...periods.map((row) => Math.abs(row.value ?? 0)), 1);

    return (
        <ol aria-label={t('trailingPeriods')} className="m-0 grid list-none grid-cols-3 gap-2 p-0">
            {periods.map(({ period, value }) => (
                <li key={`${period.year}-${period.period}`} className="grid gap-1 text-xs">
                    <svg width={48} height={20} viewBox="0 0 48 20" aria-hidden={true}>
                        <rect
                            x={0}
                            y={value === null ? 18 : 20 - (18 * Math.abs(value)) / top}
                            width={48}
                            height={value === null ? 2 : (18 * Math.abs(value)) / top}
                            rx={2}
                            className={value === null ? 'fill-border' : 'fill-accent'}
                        />
                    </svg>
                    <span className="text-text-muted">{labels.period(period, kpi.frequency)}</span>
                    <bdi dir="ltr" className={cn('font-medium tabular-nums', value === null && 'text-text-muted')}>
                        {value === null ? t('notAvailable') : labels.value(value, kpi.unit)}
                    </bdi>
                </li>
            ))}
        </ol>
    );
}

// KPIS-B09: how far the figure being typed is from its period's target, before it is saved.
function TargetDelta({ kpi, day, value }: { kpi: KpiRecord; day: string; value: string }) {
    const t = useTranslations('kpis');
    const labels = useKpiLabels();
    const at = periodOf(day, kpi.frequency);
    const target = kpi.targets.find((row) => row.year === at.year && row.period === at.period);
    const typed = Number(value);

    if (!target || value.trim() === '' || !Number.isFinite(typed)) {
        return null;
    }

    const delta = typed - target.target_value;

    return (
        <p role="status" className={cn('m-0 text-xs font-medium', labels.changeInk(delta, kpi.direction))}>
            {t('targetDelta', {
                delta: `${delta > 0 ? '+' : ''}${labels.value(delta, kpi.unit)}`,
                target: labels.value(target.target_value, kpi.unit),
            })}
        </p>
    );
}
