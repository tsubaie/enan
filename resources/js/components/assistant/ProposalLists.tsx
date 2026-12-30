import { ArrowRight, X } from 'lucide-react';
import { useFormatter, useTranslations } from 'use-intl';

import { Input } from '@/components/Input';
import { cn } from '@/lib/cn';

type Frequency = 'monthly' | 'quarterly' | 'annual';
type Unit = 'count' | 'percent' | 'sar' | 'usd' | 'points';

export type TargetRow = {
    key: string;
    year: number;
    period: number;
    /** The period is over, so its target rewrites how past results are judged. */
    ended: boolean;
    target_value: string;
};

export type SubtaskRow = {
    key: string;
    title: string;
    owner_name?: string | null;
    due_date?: string | null;
};

const valueForms = {
    count: 'valueCount',
    percent: 'valuePercent',
    sar: 'valueSar',
    usd: 'valueUsd',
    points: 'valuePoints',
} as const;

const monthsIn: Record<Frequency, number> = { monthly: 1, quarterly: 3, annual: 12 };

export const isFigure = (typed: string) => typed.trim() !== '' && Number.isFinite(Number(typed));

type TargetsProps = {
    rows: TargetRow[];
    before: Record<string, unknown>;
    unit: Unit;
    frequency: Frequency;
    editing: boolean;
    onChange: (rows: TargetRow[]) => void;
};

/** ASST-W08: every period by name with the days it covers, its present target and the proposed one. */
export function ProposalTargets({ rows, before, unit, frequency, editing, onChange }: TargetsProps) {
    const t = useTranslations('assistant');
    const kpis = useTranslations('kpis');
    const format = useFormatter();

    const held = (Array.isArray(before.targets) ? before.targets : []) as {
        key: string;
        target_value: string | null;
    }[];
    const day = (date: Date, withDay: boolean) =>
        format.dateTime(date, {
            calendar: 'gregory',
            timeZone: 'UTC',
            year: 'numeric',
            month: 'long',
            day: withDay ? 'numeric' : undefined,
        });
    const year = (value: number) => format.number(value, { useGrouping: false, maximumFractionDigits: 0 });
    const amount = (value: string) =>
        kpis(valueForms[unit], { value: format.number(Number(value), { maximumFractionDigits: 4 }) });

    const nameOf = (row: TargetRow) =>
        frequency === 'annual'
            ? year(row.year)
            : frequency === 'quarterly'
              ? kpis('quarterLabel', { quarter: row.period, year: year(row.year) })
              : day(new Date(Date.UTC(row.year, row.period - 1, 1)), false);
    const daysOf = (row: TargetRow) => {
        const months = monthsIn[frequency];

        return t('proposalPeriodDays', {
            from: day(new Date(Date.UTC(row.year, (row.period - 1) * months, 1)), true),
            to: day(new Date(Date.UTC(row.year, row.period * months, 0)), true),
        });
    };

    return (
        <ul className="divide-y divide-border/50 rounded-xl border border-border/60">
            {rows.map((row) => {
                const name = nameOf(row);
                const current = held.find((item) => item.key === row.key)?.target_value;

                return (
                    <li
                        key={row.key}
                        className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 px-3.5 py-3"
                    >
                        <div className="min-w-0 space-y-0.5">
                            <p className="flex flex-wrap items-center gap-2 text-sm font-semibold text-text">
                                {name}
                                {row.ended && (
                                    <span className="rounded-full bg-status-warn/15 px-2 py-0.5 text-[11px] font-medium text-status-warn-ink">
                                        {t('proposalPeriodEnded')}
                                    </span>
                                )}
                            </p>
                            <p className="text-xs text-text-muted">{daysOf(row)}</p>
                        </div>
                        <div className="flex items-center gap-2 text-sm tabular-nums">
                            <span className="text-text-muted">{current ? amount(current) : t('proposalNoTarget')}</span>
                            <ArrowRight className="size-3 shrink-0 text-text-faint rtl:rotate-180" aria-hidden={true} />
                            {editing ? (
                                <>
                                    <Input
                                        inputMode="decimal"
                                        dir="ltr"
                                        aria-label={t('proposalTargetFor', { period: name })}
                                        aria-invalid={!isFigure(row.target_value)}
                                        value={row.target_value}
                                        onChange={(event) =>
                                            onChange(
                                                rows.map((item) =>
                                                    item.key === row.key
                                                        ? { ...item, target_value: event.target.value }
                                                        : item,
                                                ),
                                            )
                                        }
                                        className="w-28"
                                    />
                                    {rows.length > 1 && (
                                        <DropRow
                                            label={t('proposalRemoveRow', { name })}
                                            onDrop={() => onChange(rows.filter((item) => item.key !== row.key))}
                                        />
                                    )}
                                </>
                            ) : isFigure(row.target_value) ? (
                                <span className="font-semibold text-text">{amount(row.target_value)}</span>
                            ) : (
                                <span className="font-medium text-danger">{t('proposalMissingField')}</span>
                            )}
                        </div>
                    </li>
                );
            })}
        </ul>
    );
}

type SubtasksProps = { rows: SubtaskRow[]; editing: boolean; onChange: (rows: SubtaskRow[]) => void };

/** The subtasks created with a new task. */
export function ProposalSubtasks({ rows, editing, onChange }: SubtasksProps) {
    const t = useTranslations('assistant');

    if (rows.length === 0) return null;

    return (
        <div className="space-y-1.5">
            <p className="text-xs font-medium text-text-faint">{t('proposalField_subtasks')}</p>
            <ul className="divide-y divide-border/50 rounded-xl border border-border/60">
                {rows.map((row) => (
                    <li
                        key={row.key}
                        className={cn(
                            'flex items-center gap-2 px-3.5 text-[13px]',
                            editing ? 'py-2' : 'flex-wrap justify-between py-2.5',
                        )}
                    >
                        {editing ? (
                            <>
                                <Input
                                    maxLength={500}
                                    aria-label={t('proposalField_subtaskTitle')}
                                    aria-invalid={!row.title.trim()}
                                    value={row.title}
                                    onChange={(event) =>
                                        onChange(
                                            rows.map((item) =>
                                                item.key === row.key ? { ...item, title: event.target.value } : item,
                                            ),
                                        )
                                    }
                                />
                                <DropRow
                                    label={t('proposalRemoveRow', { name: row.title })}
                                    onDrop={() => onChange(rows.filter((item) => item.key !== row.key))}
                                />
                            </>
                        ) : (
                            <>
                                <span className="font-medium text-text">{row.title}</span>
                                {(row.owner_name || row.due_date) && (
                                    <span className="flex gap-3 text-xs text-text-muted">
                                        {row.owner_name && <span>{row.owner_name}</span>}
                                        {row.due_date && <span dir="ltr">{row.due_date}</span>}
                                    </span>
                                )}
                            </>
                        )}
                    </li>
                ))}
            </ul>
        </div>
    );
}

function DropRow({ label, onDrop }: { label: string; onDrop: () => void }) {
    return (
        <button
            type="button"
            aria-label={label}
            title={label}
            onClick={onDrop}
            className="flex size-9 pointer-coarse:size-11 shrink-0 cursor-pointer items-center justify-center rounded-lg text-text-muted hover:bg-text/[0.06] hover:text-text"
        >
            <X className="size-4" aria-hidden={true} />
        </button>
    );
}
