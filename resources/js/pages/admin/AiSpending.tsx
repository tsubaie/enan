import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { cn } from '@/lib/cn';
import { formatMicros } from '@/lib/format';

import { panelCard } from './ai-parts';
import type { MonthlyUsageSummary } from './ai-types';
import type { Save } from './setting-controls';
import { settingOf, type Setting } from './types';
import { useWrite } from './write';

// AI-B04: what was spent against the limit, on what, and when to warn.
export function AiSpending({
    settings,
    usage,
    save,
    disabled,
}: {
    settings: Setting[];
    usage: MonthlyUsageSummary;
    save: Save;
    disabled: boolean;
}) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const reconcile = useWrite();
    const capability = (code: string) => {
        try {
            return t(`aiCapability_${code}` as never);
        } catch {
            return code;
        }
    };
    const currentMicros = settingOf(settings, 'ai.monthly_budget_micros').value;
    const initialDollars =
        typeof currentMicros === 'number' ? String(Number((currentMicros / 1_000_000).toFixed(2))) : '';
    const [budgetDollars, setBudgetDollars] = useState(initialDollars);
    const [budgetError, setBudgetError] = useState<string | undefined>();

    const warningRaw = settingOf(settings, 'ai.budget_warning_percent').value;
    const [warningPercent, setWarningPercent] = useState(typeof warningRaw === 'number' ? String(warningRaw) : '80');
    const [warningError, setWarningError] = useState<string | undefined>();
    const saveWarning = () => {
        const parsed = Number(warningPercent);
        if (!Number.isInteger(parsed) || parsed < 1 || parsed > 99) {
            setWarningError(t('aiWarningPercentInvalid'));
            return;
        }
        setWarningError(undefined);
        save({ key: 'ai.budget_warning_percent', value: parsed });
    };

    const committed = usage.spent_micros + usage.reserved_micros;
    const percentUsed =
        usage.limit_micros && usage.limit_micros > 0
            ? Math.min(100, Math.round((committed / usage.limit_micros) * 100))
            : 0;

    const saveBudget = () => {
        const trimmed = budgetDollars.trim();
        if (trimmed === '') {
            setBudgetError(undefined);
            save({ key: 'ai.monthly_budget_micros', value: null });
            return;
        }
        const parsed = Number(trimmed);
        if (!Number.isFinite(parsed) || parsed < 0 || parsed > 10_000) {
            setBudgetError(t('aiBudgetInvalid'));
            return;
        }
        setBudgetError(undefined);
        save({ key: 'ai.monthly_budget_micros', value: Math.round(parsed * 1_000_000) });
    };

    return (
        <div className="grid gap-4">
            <section aria-label={t('aiBudgetTitle')} className={panelCard}>
                <div className="flex flex-wrap items-baseline justify-between gap-2">
                    <div>
                        <p className="text-sm font-medium text-text">{t('aiUsageMonth', { month: usage.month })}</p>
                        <p className="text-xs text-text-muted">
                            {t('aiUsageBreakdown', {
                                spent: formatMicros(usage.spent_micros),
                                reserved: formatMicros(usage.reserved_micros),
                                remaining:
                                    usage.remaining_micros === null
                                        ? t('aiBudgetUnlimited')
                                        : formatMicros(usage.remaining_micros),
                            })}
                        </p>
                    </div>
                    {usage.limit_micros !== null && (
                        <span
                            className={cn(
                                'text-sm font-medium',
                                usage.limit_reached
                                    ? 'text-danger'
                                    : usage.approaching_limit
                                      ? 'text-warning'
                                      : 'text-text',
                            )}
                        >
                            {formatMicros(committed)} / {formatMicros(usage.limit_micros)}
                        </span>
                    )}
                </div>

                {usage.limit_micros !== null && usage.limit_micros > 0 && (
                    <div className="h-2 w-full overflow-hidden rounded-full bg-text/[0.08]">
                        <div
                            className={cn(
                                'h-full rounded-full transition-all',
                                usage.limit_reached
                                    ? 'bg-danger'
                                    : usage.approaching_limit
                                      ? 'bg-warning'
                                      : 'bg-accent',
                            )}
                            style={{ width: `${percentUsed}%` }}
                        />
                    </div>
                )}

                {usage.approaching_limit && !usage.limit_reached && (
                    <p role="status" className="text-xs text-warning">
                        {t('aiBudgetWarningNotice', { percent: usage.warning_percent })}
                    </p>
                )}

                {usage.uncertain_run_count > 0 && (
                    <div className="grid gap-2 rounded-xl border border-warning/25 bg-warning/[0.06] p-3">
                        <p role="status" className="text-xs font-medium text-warning">
                            {t('aiUncertainHolds', {
                                count: usage.uncertain_run_count,
                                amount: formatMicros(usage.uncertain_micros),
                            })}
                        </p>
                        {usage.uncertain_runs.length > 0 && (
                            <ul className="grid gap-1.5">
                                {usage.uncertain_runs.map((run) => (
                                    <li
                                        key={run.id}
                                        className="flex flex-wrap items-center justify-between gap-2 text-xs"
                                    >
                                        <span className="text-text-muted">
                                            {capability(run.capability)} · <bdi dir="ltr">{run.model}</bdi> (
                                            {formatMicros(run.uncertain_micros)})
                                        </span>
                                        <Button
                                            type="button"
                                            variant="outline"
                                            size="sm"
                                            className="h-7 rounded-full px-2.5 text-xs"
                                            disabled={reconcile.pending}
                                            onClick={() =>
                                                reconcile.send({
                                                    url: `/admin/ai/runs/${run.id}/reconcile`,
                                                    method: 'post',
                                                    data: { confirmed_micros: 0 },
                                                })
                                            }
                                        >
                                            {t('aiReleaseHold')}
                                        </Button>
                                    </li>
                                ))}
                            </ul>
                        )}
                    </div>
                )}

                <div className="grid items-start gap-4 border-t border-border/50 pt-4 sm:grid-cols-2">
                    <div className="flex items-end gap-2">
                        <div className="min-w-0 flex-1">
                            <Field label={t('aiMonthlyLimitUsd')} error={budgetError}>
                                {(control) => (
                                    <Input
                                        dir="ltr"
                                        type="number"
                                        min="0"
                                        max="10000"
                                        step="1"
                                        value={budgetDollars}
                                        onChange={(e) => {
                                            setBudgetDollars(e.target.value);
                                            setBudgetError(undefined);
                                        }}
                                        placeholder={t('aiBudgetUnlimited')}
                                        {...control}
                                    />
                                )}
                            </Field>
                        </div>
                        <Button type="button" variant="outline" size="sm" disabled={disabled} onClick={saveBudget}>
                            {c('save')}
                        </Button>
                    </div>
                    <div className="flex items-end gap-2">
                        <div className="min-w-0 flex-1">
                            <Field label={t('aiBudgetWarningPercent')} error={warningError}>
                                {(control) => (
                                    <Input
                                        dir="ltr"
                                        type="number"
                                        min="1"
                                        max="99"
                                        value={warningPercent}
                                        onChange={(e) => {
                                            setWarningPercent(e.target.value);
                                            setWarningError(undefined);
                                        }}
                                        {...control}
                                    />
                                )}
                            </Field>
                        </div>
                        <Button type="button" variant="outline" size="sm" disabled={disabled} onClick={saveWarning}>
                            {c('save')}
                        </Button>
                    </div>
                </div>
            </section>

            {usage.by_capability.length > 0 && (
                <section aria-label={t('aiUsageByCapability')} className={panelCard}>
                    <p className="text-sm font-medium">{t('aiUsageByCapability')}</p>
                    <ul className="grid gap-1.5 text-sm">
                        {usage.by_capability.map((row) => (
                            <li key={row.capability} className="flex items-center justify-between gap-4">
                                <span className="text-text">{capability(row.capability)}</span>
                                <span dir="ltr" className="font-mono text-xs text-text-muted">
                                    {formatMicros(row.spent_micros)}
                                </span>
                            </li>
                        ))}
                    </ul>
                </section>
            )}
        </div>
    );
}
