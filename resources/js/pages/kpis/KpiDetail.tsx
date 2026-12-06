import { ChevronRight, ListOrdered, Target } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useLocale, useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Checkbox } from '@/components/Checkbox';
import { ChoiceSelect } from '@/components/ChoiceSelect';
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/Dialog';
import { Gauge } from '@/components/Meter';
import { Property, PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { RecordTextField } from '@/components/RecordTextField';
import { RecordTitleField, recordTitle } from '@/components/RecordTitleField';
import { Segmented } from '@/components/Segmented';
import { TextValue } from '@/components/TextValue';
import { TrendChart } from '@/components/TrendChart';
import { useComments } from '@/entity/adapter/useComments';
import { EntityComments } from '@/entity/core/EntityComments';
import type { RecordApi } from '@/entity/core/types';
import { cn } from '@/lib/cn';
import { usePlainDate } from '@/lib/format';
import { OwnerSelect } from '@/pages/tasks/TaskPickers';
import type { Assignee } from '@/pages/tasks/types';

import { KpiReadings } from './KpiReadings';
import { KpiTargets } from './KpiTargets';
import { unitIcons, useKpiLabels } from './labels';
import { periodOf, trendSpan } from './periods';
import {
    frequencies,
    units,
    type Direction,
    type KpiPatch,
    type KpiRecord,
    type ObjectiveOption,
    type PeriodView,
    type Unit,
} from './types';

type Props = {
    kpi: KpiRecord;
    today: string;
    people: Assignee[];
    objectives: ObjectiveOption[];
    api: RecordApi<KpiPatch>;
    /** The signed-in member's name, for the mark beside the comment being written. */
    me?: string | undefined;
};

type Save = (patch: KpiPatch) => void;

// Ported from Enan's KpiRecord (KPIS-B08): a KPI is read far more often than it is edited. The
// order is what a principal asks for: the answer in a sentence, the arc that confirms it, the
// owner's own words on why it moved, who holds it, then the trend. What a KPI is maintained from
// (its readings and its year of targets) opens in a dialog, and the definition, set once, folds
// away at the end.
export function KpiDetail({ kpi, today, people, objectives, api, me }: Props) {
    const t = useTranslations('kpis');
    const common = useTranslations('common');
    const deleted = kpi.deleted_at !== null;
    const comments = useComments('kpi', kpi.id, 'kpis');

    return (
        <div className="@container grid min-w-0 gap-7">
            {deleted ? (
                <h2 tabIndex={-1} dir="auto" className={cn(recordTitle, 'plaintext px-2 outline-none')}>
                    {kpi.name}
                </h2>
            ) : (
                <RecordTitleField
                    value={kpi.name}
                    label={t('name')}
                    required={common('nameRequired')}
                    save={(name) => api.save({ name })}
                />
            )}
            <div className="grid gap-6">
                <KpiSummary kpi={kpi} today={today} />
                <KpiHeadline kpi={kpi} />
                <LatestNote kpi={kpi} />
                <fieldset disabled={deleted} data-autosave={true} className="grid min-w-0">
                    <PropertySheet layout="strip">
                        <Property label={t('owner')} quiet={true} empty={!kpi.owner}>
                            <OwnerSelect
                                value={kpi.owner?.id ?? ''}
                                owner={kpi.owner}
                                people={people}
                                onChange={(owner) => api.save({ owner_id: owner || null })}
                            />
                        </Property>
                        <Property label={t('reminders')}>
                            <Reminder kpi={kpi} save={api.save} />
                        </Property>
                        <Property label={t('objective')} quiet={true} empty={!kpi.objective_id}>
                            <ObjectiveSelect kpi={kpi} objectives={objectives} save={api.save} />
                        </Property>
                    </PropertySheet>
                </fieldset>
            </div>
            {/* The chart says what it is; its name is kept for a screen reader. */}
            <section aria-label={t('trend')} className="min-w-0">
                <KpiTrend kpi={kpi} today={today} />
            </section>
            <Maintenance kpi={kpi} today={today} editable={!deleted} />
            <Fold title={t('definition')}>
                <fieldset disabled={deleted} data-autosave={true} className="grid min-w-0 gap-6">
                    <Definition kpi={kpi} save={api.save} />
                    <RecordSection title={t('notes')}>
                        <RecordTextField
                            value={kpi.notes ?? ''}
                            label={t('notes')}
                            placeholder={common('addValue')}
                            save={(notes) => api.save({ notes })}
                        />
                    </RecordSection>
                </fieldset>
            </Fold>
            <EntityComments
                comments={kpi.comments}
                canComment={kpi.can_comment}
                maxPinned={kpi.max_pinned_comments}
                me={me}
                {...comments}
            />
        </div>
    );
}

// KPIS-B08: the answer in a sentence, before any mark.
function KpiSummary({ kpi, today }: { kpi: KpiRecord; today: string }) {
    const t = useTranslations('kpis');
    const labels = useKpiLabels();
    const view = kpi.periods[1];

    if (!view) {
        return null;
    }

    const period = labels.period(view, kpi.frequency);
    const { current, current_date: read } = kpi.meta;
    // KPIS-B31: with nothing dated in the period, the sentence says so; the last reading taken is
    // named with its age, as a last reading and not as the period's figure.
    const sentence =
        view.value === null || read === null
            ? current === null || read === null
                ? t('summaryNoReading', { period })
                : t('summaryNoReadingLast', {
                      period,
                      last: labels.value(current, kpi.unit),
                      age: labels.ago(read, today),
                  })
            : view.target === null
              ? t('summaryNoTarget', {
                    value: labels.value(view.value, kpi.unit),
                    period,
                    age: labels.ago(read, today),
                })
              : t('summary', {
                    value: labels.value(view.value, kpi.unit),
                    target: labels.value(view.target, kpi.unit),
                    period,
                    status: labels.status(view.status).toLocaleLowerCase(),
                    age: labels.ago(read, today),
                });

    return <p className="px-2 text-sm font-light text-text-muted">{sentence}</p>;
}

// KPIS-B03: the arc spans the two figures it compares, and the period it compares them in is a
// choice: the toggle moves the comparison a period either way. It opens on the effective period,
// the answer the tile the reader came from was showing.
function KpiHeadline({ kpi }: { kpi: KpiRecord }) {
    const t = useTranslations('kpis');
    const labels = useKpiLabels();
    const [chosen, setChosen] = useState('1');
    const view = kpi.periods[Number(chosen)] ?? kpi.periods[1];

    if (!view) {
        return null;
    }

    return (
        <div className="grid justify-items-center gap-4">
            <Segmented
                label={t('measuredAgainst')}
                value={chosen}
                options={kpi.periods.map((period, index) => ({
                    value: String(index),
                    label: labels.period(period, kpi.frequency),
                }))}
                onChange={setChosen}
                className="justify-self-center"
            />
            <PeriodReading kpi={kpi} view={view} />
        </div>
    );
}

function PeriodReading({ kpi, view }: { kpi: KpiRecord; view: PeriodView }) {
    const t = useTranslations('kpis');
    const labels = useKpiLabels();
    const spoken =
        view.achievement === null
            ? labels.status(view.status)
            : t('achievementOf', { percent: labels.percent(view.achievement), status: labels.status(view.status) });

    return (
        <>
            <Gauge
                achievement={view.achievement}
                tone={labels.tone(view.status)}
                label={spoken}
                start={
                    <Foot
                        label={t('currentReading')}
                        value={view.value === null ? null : labels.value(view.value, kpi.unit)}
                        empty={t('notAvailable')}
                    />
                }
                end={
                    <Foot
                        label={t('effectiveTarget')}
                        value={view.target === null ? null : labels.value(view.target, kpi.unit)}
                        empty={t('unset')}
                    />
                }
            >
                {view.achievement === null ? (
                    <span className="font-mono text-2xl font-medium tracking-tight text-text-muted tabular-nums">
                        <bdi dir="ltr">{t('notAvailable')}</bdi>
                    </span>
                ) : (
                    <>
                        <span className="text-3xl leading-none font-semibold">{labels.percent(view.achievement)}</span>
                        {/* On a KPI measured in percent, a bare percentage here would read as the measure. */}
                        <span className="text-[11px] text-text-muted">{t('ofTarget')}</span>
                    </>
                )}
            </Gauge>
            <span className={cn('rounded-full px-2.5 py-0.5 text-xs font-medium', labels.chip(view.status))}>
                {labels.status(view.status)}
            </span>
        </>
    );
}

function Foot({ label, value, empty }: { label: string; value: string | null; empty: string }) {
    return (
        <span className="grid gap-0.5">
            <span className="text-text-muted">{label}</span>
            <span className={cn('text-sm font-medium', value === null && 'text-text-muted')}>{value ?? empty}</span>
        </span>
    );
}

// KPIS-B04: the owner's own words on the newest reading that carries any: why the number moved.
function LatestNote({ kpi }: { kpi: KpiRecord }) {
    const t = useTranslations('kpis');
    const date = usePlainDate();
    const latest = kpi.readings.find((reading) => reading.note);

    if (!latest) {
        return null;
    }

    return (
        <figure className="m-0 grid gap-1 border-s-2 ps-3">
            <blockquote dir="auto" className="m-0 text-sm">
                {latest.note}
            </blockquote>
            <figcaption className="text-xs text-text-muted">
                {t('latestNote')} · <time dateTime={latest.reading_date}>{date(latest.reading_date)}</time>
            </figcaption>
        </figure>
    );
}

// KPIS-B30: whether the owner is reminded of a period with no reading. Nobody in this application
// has a login tied to a person yet, so the hint never says a reminder will arrive.
function Reminder({ kpi, save }: { kpi: KpiRecord; save: Save }) {
    const t = useTranslations('kpis');

    return (
        // The cell says it in two words; the whole sentence is the box's name, and the hint is on hover.
        <span
            title={kpi.owner ? t('reminderNoLogin', { name: kpi.owner.name }) : t('reminderNoOwner')}
            className="flex min-h-9 items-center gap-2 px-2.5 text-sm"
        >
            <Checkbox
                aria-label={t('remindersEnabled')}
                checked={kpi.reminders_enabled}
                onCheckedChange={(reminders_enabled) => save({ reminders_enabled })}
            />
            {t('remindersValue')}
        </span>
    );
}

function ObjectiveSelect({ kpi, objectives, save }: { kpi: KpiRecord; objectives: ObjectiveOption[]; save: Save }) {
    const t = useTranslations('kpis');
    const labels = useKpiLabels();
    // KPIS-B06: an objective in the trash is still listed while the KPI names it.
    const held = kpi.objective_id !== null && !objectives.some((row) => row.id === kpi.objective_id);
    const items = [
        { value: '', name: t('noObjective') },
        ...(held ? [{ value: kpi.objective_id ?? '', name: labels.objective(kpi) }] : []),
        ...objectives.map((row) => ({ value: row.id, name: row.name })),
    ];

    return (
        <ChoiceSelect
            label={t('objective')}
            value={kpi.objective_id ?? ''}
            items={items.map((item) => ({ value: item.value, text: item.name, label: item.name }))}
            onChange={(objective) => save({ objective_id: objective || null })}
        />
    );
}

// KPIS-B05: a bar a period for the reading, with the targets as a line over them.
function KpiTrend({ kpi, today }: { kpi: KpiRecord; today: string }) {
    const t = useTranslations('kpis');
    const labels = useKpiLabels();
    const locale = useLocale();
    const key = (period: { year: number; period: number }) => `${period.year}-${period.period}`;
    const targets = new Map(kpi.targets.map((row) => [key(row), row.target_value]));
    // KPIS-B05: each bar takes the colour of its own period's status, worked out by the server.
    const tones = new Map(
        kpi.history.map((row) => {
            const tone = labels.tone(row.status);

            // A period with nothing to be judged against is the plain series colour, not grey.
            return [key(row), tone === 'neutral' ? ('series' as const) : tone];
        }),
    );
    const readings = new Map<string, number>();

    // Newest first, so the first reading met in a period is the one it closed on.
    for (const reading of kpi.readings) {
        const at = key(periodOf(reading.reading_date, kpi.frequency));

        if (reading.reading_date <= today && !readings.has(at)) {
            readings.set(at, reading.value);
        }
    }

    if (readings.size === 0) {
        return <p className="px-2 text-sm text-text-muted">{t('notEnoughReadings')}</p>;
    }

    return (
        <TrendChart
            series={trendSpan(
                today,
                kpi.frequency,
                kpi.readings.map((reading) => reading.reading_date),
                kpi.targets,
            ).map((at) => ({
                key: key(at),
                label: labels.period(at, kpi.frequency),
                value: readings.get(key(at)) ?? null,
                target: targets.get(key(at)) ?? null,
                tone: tones.get(key(at)),
            }))}
            rtl={locale === 'ar'}
            labels={{
                period: t('period'),
                value: t('reading'),
                target: t('target'),
                caption: t('trendCaption', { name: kpi.name }),
            }}
            format={(amount) => labels.value(amount, kpi.unit)}
        />
    );
}

// The two things a KPI is maintained from, each saying on its face how much sits behind it.
function Maintenance({ kpi, today, editable }: { kpi: KpiRecord; today: string; editable: boolean }) {
    const t = useTranslations('kpis');
    const common = useTranslations('common');
    const [task, setTask] = useState<'readings' | 'targets' | null>(null);

    return (
        <section className="flex flex-wrap gap-2">
            <Button variant="secondary" size="sm" className="font-light" onClick={() => setTask('readings')}>
                <ListOrdered className="size-4" aria-hidden={true} />
                {t('readings')}
                <span className="text-text-muted">· {t('readingCount', { count: kpi.readings.length })}</span>
            </Button>
            <Button variant="secondary" size="sm" className="font-light" onClick={() => setTask('targets')}>
                <Target className="size-4" aria-hidden={true} />
                {t('targets')}
                <span className="text-text-muted">· {t('targetCount', { count: kpi.targets.length })}</span>
            </Button>
            <Dialog open={task !== null} onOpenChange={(open) => !open && setTask(null)}>
                {/* Only the body scrolls, so a long history never scrolls its own way out of reach. */}
                <DialogContent
                    sheet={true}
                    closeLabel={common('close')}
                    className="max-h-[85dvh] grid-rows-[auto_auto_minmax(0,1fr)] lg:max-w-3xl"
                >
                    <DialogTitle>{t(task === 'targets' ? 'targets' : 'readings')}</DialogTitle>
                    <DialogDescription dir="auto">
                        {t(task === 'targets' ? 'targetsIntro' : 'readingsIntro', { name: kpi.name })}
                    </DialogDescription>
                    <div className="min-h-0 overflow-y-auto">
                        {task === 'targets' ? (
                            <KpiTargets kpi={kpi} today={today} editable={editable} saved={() => setTask(null)} />
                        ) : (
                            <KpiReadings kpi={kpi} today={today} editable={editable} />
                        )}
                    </div>
                </DialogContent>
            </Dialog>
        </section>
    );
}

// Native disclosure: keyboard-operable, and no state of its own. The chevron turns with it.
function Fold({ title, children }: { title: string; children: ReactNode }) {
    return (
        <details className="kpi-fold">
            <summary className="flex min-h-8 cursor-pointer list-none items-center gap-1.5 px-2 text-sm font-medium">
                <ChevronRight className="size-3.5 shrink-0 rtl:rotate-180" aria-hidden={true} />
                {title}
            </summary>
            <div className="mt-2">{children}</div>
        </details>
    );
}

// What the KPI measures and how: set once, read rarely.
function Definition({ kpi, save }: { kpi: KpiRecord; save: Save }) {
    const t = useTranslations('kpis');
    const common = useTranslations('common');

    return (
        <PropertySheet layout="strip">
            <Property label={t('direction')} wide={true}>
                <DirectionToggle value={kpi.direction} onChange={(direction) => save({ direction })} />
            </Property>
            <Property label={t('unit')} quiet={true}>
                <UnitSelect value={kpi.unit} onChange={(unit) => save({ unit })} />
            </Property>
            <Property label={t('frequency')} quiet={true}>
                <ChoiceSelect
                    label={t('frequency')}
                    value={kpi.frequency}
                    items={frequencies.map((value) => ({ value, text: t(value), label: t(value) }))}
                    onChange={(frequency) => save({ frequency })}
                />
            </Property>
            <Property label={t('category')} quiet={true} empty={!kpi.category}>
                <TextValue
                    value={kpi.category ?? ''}
                    label={t('category')}
                    placeholder={common('addValue')}
                    maxLength={100}
                    save={(category) => save({ category })}
                />
            </Property>
        </PropertySheet>
    );
}

type Picker<V> = { value: V; onChange: (value: V) => void; name?: string };

export function DirectionToggle({ value, onChange, name }: Picker<Direction>) {
    const t = useTranslations('kpis');

    return (
        <Segmented
            name={name}
            label={t('direction')}
            value={value}
            options={[
                { value: 'higher', label: t('higherShort') },
                { value: 'lower', label: t('lowerShort') },
            ]}
            onChange={onChange}
        />
    );
}

export function UnitSelect({ value, onChange, name }: Picker<Unit>) {
    const t = useTranslations('kpis');
    const labels = useKpiLabels();

    return (
        <ChoiceSelect
            name={name}
            label={t('unit')}
            value={value}
            items={units.map((unit) => {
                const Icon = unitIcons[unit];

                return {
                    value: unit,
                    text: labels.unit(unit),
                    label: (
                        <span className="inline-flex items-center gap-2">
                            <Icon className="size-3.5 shrink-0 opacity-70" aria-hidden={true} />
                            {labels.unit(unit)}
                        </span>
                    ),
                };
            })}
            onChange={onChange}
        />
    );
}
