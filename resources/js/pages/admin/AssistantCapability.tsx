import { useId, useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Checkbox } from '@/components/Checkbox';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { cn } from '@/lib/cn';
import { formatMicros } from '@/lib/format';

import type { Save } from './setting-controls';
import { panel } from './types';

export type FeatureBudgetUsage = {
    spent_micros: number;
    reserved_micros: number;
    run_count: number;
    limit_micros: number | null;
    limit_reached: boolean;
};

/** ASST-B03, ASST-C01: something the Assistant can do. Its settings are out of the way while it is off. */
export function AssistantCapability({
    feature,
    icon,
    label,
    hint,
    notice,
    checked,
    capLabel,
    usage,
    replyCost = 0,
    save,
    disabled,
    locked = false,
    children,
}: {
    feature: 'chat' | 'call';
    icon: ReactNode;
    label: string;
    hint: string;
    /** Why it does not work, or cannot be switched on. */
    notice?: ReactNode;
    checked: boolean;
    capLabel: string;
    usage: FeatureBudgetUsage;
    replyCost?: number;
    save: Save;
    disabled: boolean;
    /** It cannot be switched on as things are. */
    locked?: boolean;
    children?: ReactNode;
}) {
    const hintId = useId();

    return (
        <section aria-label={label} className={panel}>
            <label className="flex cursor-pointer items-center gap-4 p-4">
                <span
                    aria-hidden={true}
                    className={cn(
                        'grid size-10 shrink-0 place-items-center rounded-xl [&_svg]:size-5',
                        checked ? 'bg-accent/15 text-accent' : 'bg-text/[0.06] text-text-muted',
                    )}
                >
                    {icon}
                </span>
                <span className="grid min-w-0 flex-1 gap-0.5">
                    <span className="text-nav font-medium text-text">{label}</span>
                    <span id={hintId} className="text-sm leading-relaxed text-text-muted">
                        {hint}
                    </span>
                </span>
                <Checkbox
                    checked={checked}
                    disabled={disabled || locked}
                    aria-label={label}
                    aria-describedby={hintId}
                    onCheckedChange={(value) => save({ key: `ai.assistant_${feature}_enabled`, value: Boolean(value) })}
                />
            </label>
            {notice && (
                <p role="status" className="px-4 py-3 text-sm leading-relaxed text-status-warn-ink">
                    {notice}
                </p>
            )}
            {children}
            {checked && (
                <Spending
                    feature={feature}
                    capLabel={capLabel}
                    usage={usage}
                    replyCost={replyCost}
                    save={save}
                    disabled={disabled}
                />
            )}
        </section>
    );
}

function Spending({
    feature,
    capLabel,
    usage,
    replyCost,
    save,
    disabled,
}: {
    feature: 'chat' | 'call';
    capLabel: string;
    usage: FeatureBudgetUsage;
    replyCost: number;
    save: Save;
    disabled: boolean;
}) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const limit = usage.limit_micros;
    // What a reply under way has set aside counts against the limit too.
    const used = usage.spent_micros + usage.reserved_micros;
    const [open, setOpen] = useState(false);
    const [dollars, setDollars] = useState(limit === null ? '' : String(Number((limit / 1_000_000).toFixed(2))));
    const [error, setError] = useState<string | undefined>();

    const saveCap = () => {
        const parsed = Number(dollars.trim());
        if (!Number.isFinite(parsed) || parsed < 0 || parsed > 10_000) {
            setError(t('aiBudgetInvalid'));
            return;
        }
        save({
            key: `ai.assistant_${feature}_monthly_budget_micros`,
            value: dollars.trim() === '' ? null : Math.round(parsed * 1_000_000),
        });
    };

    return (
        <div className="grid gap-3 px-4 py-3">
            <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1">
                <p className={cn('text-sm', usage.limit_reached ? 'text-danger' : 'text-text-muted')}>
                    {limit === null
                        ? t('aiAssistantSpent', { spent: formatMicros(used) })
                        : t('aiAssistantSpentOf', { spent: formatMicros(used), limit: formatMicros(limit) })}
                </p>
                <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    className="-me-3"
                    aria-expanded={open}
                    onClick={() => setOpen(!open)}
                >
                    {t('aiAssistantChangeCap')}
                </Button>
            </div>
            {limit !== null && (
                <div aria-hidden={true} className="h-1 overflow-hidden rounded-full bg-text/10">
                    <div
                        className={cn('h-full rounded-full', usage.limit_reached ? 'bg-danger' : 'bg-accent')}
                        style={{ width: `${limit > 0 ? Math.min(100, (used / limit) * 100) : 100}%` }}
                    />
                </div>
            )}
            {usage.limit_reached && (
                <p role="status" className="text-sm text-danger">
                    {t('aiAssistantFeatureLimitReached')}
                </p>
            )}
            {open && (
                <div className="grid gap-2">
                    <div className="flex items-end gap-2">
                        <div className="w-full max-w-60">
                            <Field label={capLabel} error={error}>
                                {(control) => (
                                    <Input
                                        {...control}
                                        dir="ltr"
                                        type="number"
                                        min="0"
                                        max="10000"
                                        step="any"
                                        value={dollars}
                                        placeholder={t('aiBudgetUnlimited')}
                                        onChange={(event) => {
                                            setDollars(event.target.value);
                                            setError(undefined);
                                        }}
                                    />
                                )}
                            </Field>
                        </div>
                        <Button type="button" variant="outline" disabled={disabled} onClick={saveCap}>
                            {c('save')}
                        </Button>
                    </div>
                    {replyCost > 0 && (
                        <p className="text-xs leading-relaxed text-text-muted">
                            {/* Rounded up to the cent: a limit of exactly this amount lets a reply through. */}
                            {t('aiAssistantReplyCost', {
                                amount: formatMicros(Math.ceil(replyCost / 10_000) * 10_000),
                            })}
                        </p>
                    )}
                </div>
            )}
        </div>
    );
}
