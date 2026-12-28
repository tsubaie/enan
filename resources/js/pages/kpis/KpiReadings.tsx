import { Form } from '@inertiajs/react';
import { ChevronRight, Plus, Trash2 } from 'lucide-react';
import { useId, useRef, useState, type ComponentProps } from 'react';
import { flushSync } from 'react-dom';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { CountCircle } from '@/components/CountCircle';
import { DatePicker } from '@/components/DatePicker';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { useAction } from '@/entity/adapter/useAction';
import { cn } from '@/lib/cn';
import { useCount, usePlainDate } from '@/lib/format';

import { useKpiLabels } from './labels';
import type { KpiRecord, Reading, Unit } from './types';

type Props = { kpi: KpiRecord; today: string; editable: boolean };

// Ported from Enan's KpiReadings (KPIS-B09): the reading history, newest first, folded away under
// its heading as the targets and the definition are. The button a reading is added with stays in
// view beside the heading, since adding is what the part is opened for.
export function KpiReadings({ kpi, today, editable }: Props) {
    const t = useTranslations('kpis');
    const common = useTranslations('common');
    const count = useCount();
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
                        className="press flex min-h-8 cursor-pointer items-center gap-1.5 rounded-lg px-2 text-sm font-medium outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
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
                            <CountCircle className="bg-text/8 text-[0.6875rem] font-medium">
                                {count(kpi.readings.length)}
                            </CountCircle>
                        )}
                    </button>
                </h3>
                {editable && !adding && (
                    <Button
                        variant="ghost"
                        size="sm"
                        className="h-7 rounded-full px-2.5 text-xs text-text-muted hover:text-text"
                        onClick={() => setAdding(true)}
                    >
                        <Plus className="size-3.5" aria-hidden={true} />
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
                <div className="overflow-hidden rounded-2xl bg-text/[0.03] ring-1 ring-text/[0.08]">
                    <table className="w-full border-collapse text-sm">
                        <caption className="sr-only">{t('readingsCaption', { name: kpi.name })}</caption>
                        <thead className="bg-text/[0.03] text-[0.6875rem] font-medium text-text-muted/80">
                            <tr>
                                <th scope="col" className="px-3.5 py-2.5 text-start font-medium">
                                    {t('date')}
                                </th>
                                <th scope="col" className="px-3.5 py-2.5 text-end font-medium">
                                    {t('reading')}
                                </th>
                                <th scope="col" className="px-3.5 py-2.5 text-start font-medium">
                                    {t('note')}
                                </th>
                                {editable && (
                                    <th scope="col" className="w-10 sr-only">
                                        {common('delete')}
                                    </th>
                                )}
                            </tr>
                        </thead>
                        <tbody className="divide-y divide-text/[0.06]">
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
                </div>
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
    const common = useTranslations('common');
    const labels = useKpiLabels();
    const date = usePlainDate();

    return (
        <tr className="hover-reveal transition-colors hover:bg-text/[0.04]">
            <td className="px-3.5 py-2.5 text-xs whitespace-nowrap text-text-muted/90">
                <time dateTime={reading.reading_date}>{date(reading.reading_date)}</time>
                {reading.future && (
                    <span className="ms-2 rounded-full bg-accent/14 px-2 py-0.5 text-[0.6875rem] font-medium text-accent">
                        {t('futureReading')}
                    </span>
                )}
            </td>
            <td className="px-3.5 py-2.5 text-end text-[0.8125rem] font-semibold whitespace-nowrap text-text tabular-nums">
                {labels.value(reading.value, kpi.unit)}
            </td>
            <td className="px-2 py-1.5">
                {editable ? (
                    <span className="property-quiet block">
                        <Input
                            aria-label={t('note')}
                            placeholder={common('addValue')}
                            autoComplete="off"
                            maxLength={2000}
                            defaultValue={reading.note ?? ''}
                            className="h-8 text-[0.8125rem] placeholder:text-text-muted/35"
                            onBlur={(event) => {
                                const next = event.target.value.trim();

                                if (next !== (reading.note ?? '')) {
                                    note(next || null);
                                }
                            }}
                        />
                    </span>
                ) : (
                    <span dir="auto" className="px-1.5 text-[0.8125rem] text-text-muted">
                        {reading.note || '—'}
                    </span>
                )}
            </td>
            {editable && (
                <td className="w-10 px-2 py-1.5 text-end">
                    <span className="hover-reveal-target">
                        <Button
                            variant="ghost"
                            size="icon-sm"
                            aria-label={t('deleteReading', { date: date(reading.reading_date) })}
                            className="size-7 rounded-full text-text-muted hover:bg-danger-soft/50 hover:text-danger"
                            onClick={remove}
                        >
                            <Trash2 className="size-3.5" aria-hidden={true} />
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
        <div ref={form} className="grid gap-3 rounded-2xl bg-text/[0.04] p-3.5 ring-1 ring-text/10">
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
                            <Field
                                label={t('date')}
                                error={failed.reading_date && !clash ? errors('validation_failed') : undefined}
                            >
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
                                {Object.keys(failed).some((field) => field !== 'value' && field !== 'reading_date') && (
                                    <ErrorPanel>{common('error')}</ErrorPanel>
                                )}
                            </div>
                        </>
                    );
                }}
            </Form>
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
                className="text-start tabular-nums"
                // A unit is a sign or a word, and the figure keeps clear of either.
                style={symbol ? { paddingInlineEnd: `calc(${symbol.length}ch + 1.25rem)` } : undefined}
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
