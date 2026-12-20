import { ChevronRight, Plus, UserRound, Bell, Target } from 'lucide-react';
import { useRef, useState, type ReactNode, type RefObject } from 'react';
import { useLocale, useTranslations } from 'use-intl';

import { Checkbox } from '@/components/Checkbox';
import { ChoiceSelect } from '@/components/ChoiceSelect';
import { Gauge } from '@/components/Meter';
import { Property, PropertySheet } from '@/components/Property';
import { RecordTextField } from '@/components/RecordTextField';
import { RecordTitleField, recordTitle } from '@/components/RecordTitleField';
import { Segmented } from '@/components/Segmented';
import { TextValue } from '@/components/TextValue';
import { TrendChart } from '@/components/TrendChart';
import { useComments } from '@/entity/adapter/useComments';
import { EntityComments } from '@/entity/core/EntityComments';
import type { RecordApi } from '@/entity/core/types';
import type { Mentionable } from '@/components/markdown/mentions';
import { cn } from '@/lib/cn';
import { usePlainDate } from '@/lib/format';
import { OwnerSelect } from '@/pages/tasks/TaskPickers';
import type { Assignee } from '@/pages/tasks/types';

import { KpiReadings } from './KpiReadings';
import { KpiTargets, type TargetFocus } from './KpiTargets';
import { unitIcons, useKpiLabels } from './labels';
import { periodIndex, trendSpan } from './periods';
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
    /** EP-B54: everyone a comment can mention. */
    mentionable?: Mentionable[] | undefined;
};

type Save = (patch: KpiPatch) => void;

// Ported from Enan's KpiRecord (KPIS-B08): a KPI is read far more often than it is edited. The
// order is what a principal asks for: the answer in a sentence, the arc that confirms it, the
// owner's own words on why it moved, who holds it, then the trend. What a KPI is maintained from
// (its readings and its year of targets) opens in a dialog, and the definition, set once, folds
// away at the end.
export function KpiDetail({ kpi, today, people, objectives, api, me, mentionable }: Props) {
    const t = useTranslations('kpis');
    const common = useTranslations('common');
    const deleted = kpi.deleted_at !== null;
    const readOnly = deleted || kpi.can_edit === false;
    const canSetTargets = !deleted && kpi.can_set_targets !== false;
    const comments = useComments('kpi', kpi.id, 'kpis');
    const [chosenPeriod, setChosenPeriod] = useState('1');
    const targetsFold = useRef<HTMLDetailsElement>(null);
    const [targetFocus, setTargetFocus] = useState<TargetFocus | null>(null);
    const activeView = kpi.periods[Number(chosenPeriod)] ?? kpi.periods[1];
    const activePeriodKey = activeView ? `${activeView.year}-${activeView.period}` : undefined;
    const periodKeys = kpi.periods.map((period) => `${period.year}-${period.period}`);
    const selectPeriodKey = (periodKey: string) => {
        const index = periodKeys.indexOf(periodKey);
        if (index >= 0) setChosenPeriod(String(index));
    };
    const openTargetsFor = (view: PeriodView) => {
        if (targetsFold.current) {
            targetsFold.current.open = true;
            targetsFold.current.scrollIntoView?.({ behavior: 'smooth', block: 'nearest' });
        }
        setTargetFocus((prev) => ({ year: view.year, period: view.period, seq: (prev?.seq ?? 0) + 1 }));
    };

    return (
        <div className="@container grid min-w-0 gap-7">
            <div className="record-hero grid min-w-0 gap-1">
                {readOnly ? (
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
                <KpiSummary kpi={kpi} today={today} />
            </div>
            <div className="grid min-w-0 gap-6">
                <KpiHeadline
                    kpi={kpi}
                    chosen={chosenPeriod}
                    onChoose={setChosenPeriod}
                    onSetTarget={canSetTargets ? openTargetsFor : undefined}
                />
                <LatestNote kpi={kpi} />
                <fieldset disabled={readOnly} data-autosave={true} className="grid min-w-0">
                    <PropertySheet>
                        <Property icon={UserRound} label={t('owner')} quiet={true} empty={!kpi.owner}>
                            <OwnerSelect
                                value={kpi.owner?.id ?? ''}
                                owner={kpi.owner}
                                people={people}
                                onChange={(owner) => api.save({ owner_id: owner || null })}
                            />
                        </Property>
                        <Property icon={Bell} label={t('reminders')}>
                            <Reminder kpi={kpi} save={api.save} />
                        </Property>
                        <Property icon={Target} label={t('objective')} quiet={true} empty={!kpi.objective_id}>
                            <ObjectiveSelect kpi={kpi} objectives={objectives} save={api.save} />
                        </Property>
                    </PropertySheet>
                </fieldset>
            </div>
            {/* The chart says what it is; its name is kept for a screen reader. */}
            <section aria-label={t('trend')} className="min-w-0">
                <KpiTrend
                    kpi={kpi}
                    today={today}
                    focus={activeView}
                    currentKey={activePeriodKey}
                    selectableKeys={periodKeys}
                    onSelect={selectPeriodKey}
                />
            </section>
            <KpiReadings kpi={kpi} today={today} editable={!deleted} />
            <Fold title={t('targets')} detailsRef={targetsFold}>
                <KpiTargets kpi={kpi} today={today} editable={canSetTargets} focusTarget={targetFocus} />
            </Fold>
            <Fold title={t('definition')}>
                <fieldset disabled={readOnly} data-autosave={true} className="grid min-w-0">
                    <Definition kpi={kpi} save={api.save} />
                </fieldset>
            </Fold>
            <EntityComments
                comments={kpi.comments}
                canComment={kpi.can_comment}
                maxPinned={kpi.max_pinned_comments}
                me={me}
                people={mentionable}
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
    const { current_date: read } = kpi.meta;
    const sentence =
        view.value === null || read === null
            ? t('summaryNoReading', { period })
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
function KpiHeadline({
    kpi,
    chosen,
    onChoose,
    onSetTarget,
}: {
    kpi: KpiRecord;
    chosen: string;
    onChoose: (value: string) => void;
    onSetTarget?: (view: PeriodView) => void;
}) {
    const t = useTranslations('kpis');
    const labels = useKpiLabels();
    const view = kpi.periods[Number(chosen)] ?? kpi.periods[1];

    if (!view) {
        return null;
    }

    return (
        <div className="grid min-w-0 justify-items-center gap-4">
            <Segmented
                label={t('measuredAgainst')}
                value={chosen}
                options={kpi.periods.map((period, index) => ({
                    value: String(index),
                    label: labels.period(period, kpi.frequency),
                }))}
                onChange={onChoose}
                className="max-w-full justify-self-center [&>label]:h-auto [&>label]:min-h-8 [&>label]:whitespace-normal [&>label]:text-center"
            />
            <PeriodReading kpi={kpi} view={view} onSetTarget={onSetTarget} />
        </div>
    );
}

function PeriodReading({
    kpi,
    view,
    onSetTarget,
}: {
    kpi: KpiRecord;
    view: PeriodView;
    onSetTarget?: (view: PeriodView) => void;
}) {
    const t = useTranslations('kpis');
    const labels = useKpiLabels();
    const spoken =
        view.achievement === null
            ? labels.status(view.status)
            : t('achievementOf', { percent: labels.percent(view.achievement), status: labels.status(view.status) });

    const missingTarget = view.target === null;

    return (
        <>
            <Gauge
                achievement={view.achievement}
                tone={labels.tone(view.status)}
                dashed={missingTarget}
                label={spoken}
                start={
                    <Foot
                        label={t('currentReading')}
                        value={view.value === null ? null : labels.value(view.value, kpi.unit)}
                        empty={t('notAvailable')}
                    />
                }
                end={
                    missingTarget && onSetTarget ? (
                        <span className="grid justify-items-center gap-0.5 text-center">
                            <span className="text-text-muted">{t('effectiveTarget')}</span>
                            <button
                                type="button"
                                className="inline-flex cursor-pointer items-center gap-1 whitespace-nowrap text-sm font-medium text-accent underline-offset-4 outline-none hover:underline focus-visible:rounded focus-visible:ring-3 focus-visible:ring-ring/50"
                                onClick={() => onSetTarget(view)}
                            >
                                <Plus className="size-3.5 shrink-0" aria-hidden={true} />
                                {t('setTarget')}
                            </button>
                        </span>
                    ) : (
                        <Foot
                            label={t('effectiveTarget')}
                            value={view.target === null ? null : labels.value(view.target, kpi.unit)}
                            empty={t('unset')}
                        />
                    )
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
            {missingTarget && (
                <p className="m-0 text-center text-xs text-text-muted">
                    {t(onSetTarget ? 'noTargetHintAction' : 'noTargetHint', {
                        period: labels.period(view, kpi.frequency),
                    })}
                </p>
            )}
        </>
    );
}

function Foot({ label, value, empty }: { label: string; value: string | null; empty: string }) {
    return (
        <span className="grid justify-items-center gap-0.5 text-center">
            <span className="text-text-muted">{label}</span>
            <span
                className={cn(
                    'whitespace-nowrap text-sm font-medium tabular-nums',
                    value === null && 'text-text-muted',
                )}
            >
                {value ?? empty}
            </span>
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
function KpiTrend({
    kpi,
    today,
    focus,
    currentKey,
    selectableKeys,
    onSelect,
}: {
    kpi: KpiRecord;
    today: string;
    focus?: PeriodView;
    currentKey?: string;
    selectableKeys?: string[];
    onSelect?: (key: string) => void;
}) {
    const t = useTranslations('kpis');
    const labels = useKpiLabels();
    const locale = useLocale();
    const key = (period: { year: number; period: number }) => `${period.year}-${period.period}`;
    const targets = new Map(kpi.targets.map((row) => [key(row), row.target_value]));
    const historyByPeriod = new Map(kpi.history.map((period) => [key(period), period]));
    // Include toggled periods (such as next year's Q1) so the chart can slide to show them.
    for (const period of kpi.periods) {
        if (!historyByPeriod.has(key(period))) {
            historyByPeriod.set(key(period), period);
        }
    }

    if (kpi.history.length === 0) {
        return <p className="px-2 text-sm text-text-muted">{t('notEnoughReadings')}</p>;
    }

    const earliestReadingIndex = periodIndex(kpi.history[0]!, kpi.frequency);

    return (
        <TrendChart
            series={trendSpan(
                today,
                kpi.frequency,
                kpi.readings.map((reading) => reading.reading_date),
                kpi.targets,
                focus ? { year: focus.year, period: focus.period } : undefined,
            ).map((at) => {
                const entry = historyByPeriod.get(key(at));
                // Periods between history's year-end cap and a far-future effective target have no
                // target by KPIS-B02, so carrying forward `meta.current` in neutral tone keeps the
                // trend free of blank gaps.
                const carried =
                    !entry && periodIndex(at, kpi.frequency) > earliestReadingIndex && kpi.meta.current !== null;

                return {
                    key: key(at),
                    label: labels.period(at, kpi.frequency),
                    value: entry ? entry.value : carried ? kpi.meta.current : null,
                    target: targets.get(key(at)) ?? null,
                    tone: entry ? labels.tone(entry.status) : carried ? 'neutral' : undefined,
                };
            })}
            rtl={locale.startsWith('ar')}
            currentKey={currentKey}
            selectableKeys={selectableKeys}
            onSelect={onSelect}
            labels={{
                period: t('period'),
                value: t('reading'),
                target: t('target'),
                caption: t('trendCaption', { name: kpi.name }),
            }}
            format={(amount) => labels.value(amount, kpi.unit)}
            formatCompact={(amount) => labels.compact(amount, kpi.unit)}
        />
    );
}

// The two things a KPI is maintained from, each saying on its face how much sits behind it.
// Native disclosure: keyboard-operable, and no state of its own. The chevron turns with it.
function Fold({
    title,
    children,
    detailsRef,
}: {
    title: string;
    children: ReactNode;
    detailsRef?: RefObject<HTMLDetailsElement | null>;
}) {
    return (
        <details ref={detailsRef} className="kpi-fold">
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
        <PropertySheet>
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
            <Property label={t('notes')} quiet={true} empty={!kpi.notes}>
                <RecordTextField
                    value={kpi.notes ?? ''}
                    label={t('notes')}
                    placeholder={common('addValue')}
                    save={(notes) => save({ notes })}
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
