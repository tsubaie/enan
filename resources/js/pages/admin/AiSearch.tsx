import { router, usePage } from '@inertiajs/react';
import { AlertTriangle, CircleCheck } from 'lucide-react';
import { useEffect, useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { cn } from '@/lib/cn';
import { formatMicros } from '@/lib/format';

import { Disclosure, SwitchRow, useAiErrorLabel } from './ai-parts';
import type { AiOverview } from './ai-types';
import type { Save } from './setting-controls';
import { panel, settingOf, type Setting } from './types';
import { useWrite } from './write';

// AI-B15: explicit admin consent, egress summary, backfill cap, and pause/resume/clear controls.
export function AiSearch({
    settings,
    ai,
    save,
    disabled,
    children,
}: {
    settings: Setting[];
    ai: AiOverview;
    save: Save;
    disabled: boolean;
    /** The model it searches with. */
    children: ReactNode;
}) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const errorFor = useAiErrorLabel();
    const control = useWrite();
    const clear = useWrite();
    const [confirmClear, setConfirmClear] = useState(false);

    const semantic = ai.semantic_search;
    const dest = ai.destinations.embedding;
    const textDestination = ai.destinations.text;
    const flash = usePage().flash as { semantic_index_cleared?: boolean } | undefined;

    const capMicros = settingOf(settings, 'ai.semantic_backfill_budget_micros').value;
    const initialCap = typeof capMicros === 'number' ? String(Number((capMicros / 1_000_000).toFixed(2))) : '';
    const [capDollars, setCapDollars] = useState(initialCap);
    const [capError, setCapError] = useState<string | undefined>();

    const aiEnabled = settingOf(settings, 'ai.enabled').value === true;
    const blockedByLocalOnly = semantic.enabled && dest.blocked_by_local_only;
    const waitingForAi = semantic.enabled && !aiEnabled;

    const canApprove =
        semantic.pgvector_available && dest.configured && !dest.blocked_by_local_only && !dest.unusable_reason;
    const missingEmbeddings =
        semantic.enabled &&
        !semantic.indexing_in_progress &&
        semantic.indexed_records < semantic.total_eligible_records &&
        !semantic.paused &&
        !semantic.needs_reapproval &&
        !waitingForAi &&
        !blockedByLocalOnly;
    const statusKey = !semantic.enabled
        ? 'aiSemanticStatus_off'
        : blockedByLocalOnly
          ? 'aiSemanticStatus_blocked'
          : semantic.needs_reapproval
            ? 'aiSemanticStatus_reapproval'
            : waitingForAi
              ? 'aiSemanticStatus_waitingAi'
              : semantic.paused
                ? 'aiSemanticStatus_paused'
                : semantic.indexing_in_progress
                  ? 'aiSemanticStatus_indexing'
                  : missingEmbeddings
                    ? 'aiSemanticStatus_waiting'
                    : 'aiSemanticStatus_active';
    const statusTone = !semantic.enabled
        ? 'bg-text/[0.06] text-text-muted'
        : blockedByLocalOnly || semantic.needs_reapproval || missingEmbeddings
          ? 'bg-warning/15 text-warning'
          : waitingForAi || semantic.paused
            ? 'bg-warning/10 text-warning'
            : semantic.indexing_in_progress
              ? 'bg-accent/15 text-accent'
              : 'bg-success/10 text-success';

    const totalEligible = semantic.total_eligible_records;
    const indexedCount = Math.min(semantic.indexed_records, totalEligible);
    const progressPercent =
        totalEligible === 0
            ? semantic.enabled && !semantic.indexing_in_progress
                ? 100
                : 0
            : Math.min(100, Math.round((indexedCount / totalEligible) * 100));
    const isComplete =
        semantic.enabled &&
        !blockedByLocalOnly &&
        !waitingForAi &&
        !semantic.paused &&
        !semantic.needs_reapproval &&
        !semantic.indexing_in_progress &&
        indexedCount >= totalEligible;
    const showProgressBar =
        !isComplete &&
        (semantic.enabled || semantic.indexed_records > 0) &&
        (semantic.indexing_in_progress || (totalEligible > 0 && indexedCount < totalEligible));
    const progressFillTone =
        blockedByLocalOnly || semantic.needs_reapproval || semantic.paused || waitingForAi ? 'bg-warning' : 'bg-accent';

    const updatingAliases =
        semantic.aliases_enabled &&
        semantic.aliases_indexed < totalEligible &&
        !semantic.paused &&
        !waitingForAi &&
        !semantic.needs_reapproval &&
        !blockedByLocalOnly;
    useEffect(() => {
        if (!semantic.indexing_in_progress && !updatingAliases && !missingEmbeddings) return;
        let polls = 0;
        const timer = window.setInterval(() => {
            router.reload({ only: ['ai'] });
            if (!semantic.indexing_in_progress && ++polls >= 20) window.clearInterval(timer);
        }, 3000);
        return () => window.clearInterval(timer);
    }, [semantic.indexing_in_progress, updatingAliases, semantic.aliases_indexed, missingEmbeddings, indexedCount]);

    const saveCap = () => {
        const trimmed = capDollars.trim();
        if (trimmed === '') {
            setCapError(undefined);
            save({ key: 'ai.semantic_backfill_budget_micros', value: null });
            return;
        }
        const parsed = Number(trimmed);
        if (!Number.isFinite(parsed) || parsed < 0 || parsed > 10_000) {
            setCapError(t('aiBudgetInvalid'));
            return;
        }
        setCapError(undefined);
        save({ key: 'ai.semantic_backfill_budget_micros', value: Math.round(parsed * 1_000_000) });
    };

    const sendAction = (action: 'enable' | 'disable' | 'pause' | 'resume') =>
        control.send({ url: '/admin/ai/semantic-search', method: 'put', data: { action } });

    // What is sent, where and at what cost is in sight whenever approval is asked for.
    const approving = !semantic.enabled || semantic.needs_reapproval;

    return (
        <div className="grid gap-4">
            <div className={panel}>
                {children}
                <SwitchRow
                    label={t('aiSemanticEnabled')}
                    hint={t('aiSemanticDescription')}
                    checked={semantic.enabled}
                    disabled={control.pending || (!semantic.enabled && !canApprove)}
                    onChange={(next) => sendAction(next ? 'enable' : 'disable')}
                />

                <div className="grid gap-4 p-4">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <span className="text-xs font-medium text-text-muted">{t('aiSemanticStatusLabel')}</span>
                        <span
                            className={cn(
                                'inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-xs font-medium',
                                statusTone,
                            )}
                        >
                            {isComplete && <CircleCheck className="size-3.5 shrink-0" aria-hidden={true} />}
                            {isComplete ? (
                                <>
                                    <span>{t('aiSemanticProgressDone')}</span>
                                    {totalEligible > 0 && (
                                        <span className="tabular-nums">
                                            · {indexedCount}/{totalEligible}
                                        </span>
                                    )}
                                </>
                            ) : (
                                t(statusKey)
                            )}
                        </span>
                    </div>

                    {showProgressBar && (
                        <div className="grid gap-1.5">
                            <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                                <span className="font-medium text-text">{t('aiSemanticProgressLabel')}</span>
                                <span className="tabular-nums text-text-muted">
                                    {t('aiSemanticProgressCount', {
                                        indexed: indexedCount,
                                        total: totalEligible,
                                        percent: progressPercent,
                                    })}
                                    {semantic.indexing_in_progress ? ` · ${t('aiSemanticProgressRunning')}` : ''}
                                </span>
                            </div>
                            <div
                                role="progressbar"
                                aria-label={t('aiSemanticProgressLabel')}
                                aria-valuemin={0}
                                aria-valuemax={100}
                                aria-valuenow={progressPercent}
                                className="h-2 w-full overflow-hidden rounded-full bg-text/[0.08]"
                            >
                                <div
                                    className={cn(
                                        'h-full rounded-full transition-[width] duration-300',
                                        progressFillTone,
                                    )}
                                    style={{ width: `${progressPercent}%` }}
                                />
                            </div>
                        </div>
                    )}

                    {!semantic.pgvector_available && (
                        <div
                            role="status"
                            className="flex items-start gap-2 rounded-xl bg-warning/10 p-3 text-xs text-warning"
                        >
                            <AlertTriangle className="mt-0.5 size-4 shrink-0" aria-hidden={true} />
                            <div className="grid min-w-0 gap-2">
                                <p>{t('aiSemanticPgvectorMissing')}</p>
                                <code
                                    dir="ltr"
                                    className="overflow-x-auto rounded-lg bg-text/[0.08] px-2.5 py-1.5 text-start text-text"
                                >
                                    docker compose pull postgres && docker compose up -d postgres
                                </code>
                            </div>
                        </div>
                    )}

                    {blockedByLocalOnly && (
                        <p
                            role="alert"
                            className="flex items-start gap-2 rounded-xl bg-warning/10 p-3 text-xs text-warning"
                        >
                            <AlertTriangle className="mt-0.5 size-4 shrink-0" aria-hidden={true} />
                            <span>{t('aiBlockedByLocalOnly')}</span>
                        </p>
                    )}

                    {waitingForAi && !blockedByLocalOnly && (
                        <p
                            role="status"
                            className="flex items-start gap-2 rounded-xl bg-warning/10 p-3 text-xs text-warning"
                        >
                            <AlertTriangle className="mt-0.5 size-4 shrink-0" aria-hidden={true} />
                            <span>{t('aiSemanticWaitingForAi')}</span>
                        </p>
                    )}

                    {semantic.needs_reapproval && (
                        <div
                            role="alert"
                            className="flex flex-wrap items-center justify-between gap-3 rounded-xl bg-warning/10 p-3 text-xs text-warning"
                        >
                            <p className="flex min-w-0 flex-1 items-start gap-2">
                                <AlertTriangle className="mt-0.5 size-4 shrink-0" aria-hidden={true} />
                                <span>{t('aiSemanticReapprovalRequired')}</span>
                            </p>
                            <Button
                                type="button"
                                size="sm"
                                disabled={!canApprove || control.pending}
                                onClick={() => sendAction('enable')}
                            >
                                {t('aiSemanticRenewApproval')}
                            </Button>
                        </div>
                    )}

                    {control.errors.semantic_search && (
                        <p role="alert" className="text-xs text-danger">
                            {errorFor(control.errors.semantic_search, t('aiDestinationUnusable'))}
                        </p>
                    )}

                    {flash?.semantic_index_cleared && (
                        <p role="status" className="text-xs text-success">
                            {t('aiSemanticIndexCleared')}
                        </p>
                    )}

                    <div className="flex flex-wrap gap-2 empty:hidden">
                        {semantic.enabled && semantic.paused && (
                            <Button
                                type="button"
                                size="sm"
                                disabled={control.pending}
                                onClick={() => sendAction('resume')}
                            >
                                {t('aiSemanticResume')}
                            </Button>
                        )}
                        {(missingEmbeddings || (semantic.aliases_failed > 0 && !semantic.paused && !waitingForAi)) &&
                            canApprove && (
                                <Button
                                    type="button"
                                    size="sm"
                                    disabled={control.pending}
                                    onClick={() => sendAction('resume')}
                                >
                                    {t('aiSemanticRebuild')}
                                </Button>
                            )}
                    </div>
                </div>
            </div>

            <div className={panel}>
                {semantic.enabled && (
                    <Disclosure label={t('aiSearchLanguages')}>
                        <div className="divide-y divide-text/[0.06]">
                            <SwitchRow
                                label={t('aiSearchAliases')}
                                hint={
                                    semantic.refinement_target
                                        ? t('aiSearchAliasesHint', {
                                              model: textDestination.model ?? '',
                                              destination: textDestination.destination_label ?? '',
                                              indexed: semantic.aliases_indexed,
                                              total: totalEligible,
                                          })
                                        : t('aiSearchRefinementNeedModel')
                                }
                                checked={semantic.aliases_enabled}
                                disabled={
                                    control.pending ||
                                    (!semantic.aliases_enabled &&
                                        (!aiEnabled ||
                                            !semantic.refinement_target ||
                                            semantic.needs_reapproval ||
                                            blockedByLocalOnly))
                                }
                                onChange={(next) =>
                                    control.send({
                                        url: '/admin/ai/semantic-search',
                                        method: 'put',
                                        data: next
                                            ? { action: 'aliases', target: semantic.refinement_target }
                                            : { action: 'stop_aliases' },
                                    })
                                }
                            />
                            <SwitchRow
                                label={t('aiSearchRefinement')}
                                hint={
                                    semantic.refinement_target
                                        ? t(
                                              semantic.aliases_enabled
                                                  ? 'aiSearchRefinementIndexed'
                                                  : 'aiSearchRefinementHint',
                                              {
                                                  model: textDestination.model ?? '',
                                                  destination: textDestination.destination_label ?? '',
                                              },
                                          )
                                        : t('aiSearchRefinementNeedModel')
                                }
                                checked={semantic.refinement_enabled}
                                disabled={
                                    control.pending ||
                                    (!semantic.refinement_enabled &&
                                        (!aiEnabled ||
                                            !semantic.refinement_target ||
                                            semantic.needs_reapproval ||
                                            blockedByLocalOnly))
                                }
                                onChange={(next) =>
                                    control.send({
                                        url: '/admin/ai/semantic-search',
                                        method: 'put',
                                        data: next
                                            ? { action: 'refine', target: semantic.refinement_target }
                                            : { action: 'stop_refining' },
                                    })
                                }
                            />
                        </div>
                    </Disclosure>
                )}
                <Disclosure key={String(approving)} label={t('aiSearchData')} initiallyOpen={approving}>
                    <div className="grid gap-4 px-4 pb-4">
                        <div className="grid gap-3 text-xs">
                            <div className="grid gap-1">
                                <span className="font-medium text-text">{t('aiSemanticDestination')}</span>
                                {dest.configured && dest.destination_label ? (
                                    <p className="text-text-muted">
                                        <span>
                                            {dest.destination_kind === 'local'
                                                ? t('aiDestinationLocal')
                                                : t('aiDestinationExternal')}
                                        </span>{' '}
                                        · <bdi dir="ltr">{dest.destination_label}</bdi>
                                        {dest.model && (
                                            <>
                                                {' '}
                                                · <bdi dir="ltr">{dest.model}</bdi>
                                            </>
                                        )}
                                    </p>
                                ) : (
                                    <p className="text-text-muted">{t('aiSemanticNeedModel')}</p>
                                )}
                                <p className="text-text-muted">{t('aiSemanticDestinationNote')}</p>
                            </div>

                            <div className="grid gap-1.5 border-t border-border/50 pt-3">
                                <span className="font-medium text-text">
                                    {t('aiSemanticEligibleRecords', { count: semantic.total_eligible_records })}
                                </span>
                                <ul className="flex flex-wrap gap-x-4 gap-y-1 text-text-muted">
                                    {semantic.eligible_modules.map((entry) => (
                                        <li key={entry.module}>
                                            {t(`aiSemanticModule_${entry.module}` as never)}: {entry.count}
                                        </li>
                                    ))}
                                </ul>
                                <p className="text-text-muted">{t('aiSemanticExcludedNote')}</p>
                            </div>

                            {semantic.estimated_backfill_micros !== null && (
                                <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border/50 pt-3">
                                    <span className="font-medium text-text">{t('aiSemanticEstimatedCost')}</span>
                                    <span className="font-mono text-text">
                                        {semantic.estimated_backfill_micros === 0 && dest.destination_kind === 'local'
                                            ? t('aiSemanticFreeLocal')
                                            : formatMicros(semantic.estimated_backfill_micros)}
                                        {semantic.estimated_price && ` · ${t('aiPricingEstimated')}`}
                                    </span>
                                </div>
                            )}
                        </div>

                        <div className="grid gap-1.5">
                            <div className="flex items-end gap-2">
                                <div className="min-w-0 flex-1">
                                    <Field label={t('aiSemanticBackfillCapUsd')} error={capError}>
                                        {(controlProps) => (
                                            <Input
                                                dir="ltr"
                                                type="number"
                                                min="0"
                                                max="10000"
                                                step="1"
                                                value={capDollars}
                                                onChange={(event) => {
                                                    setCapDollars(event.target.value);
                                                    setCapError(undefined);
                                                }}
                                                placeholder={t('aiBudgetUnlimited')}
                                                {...controlProps}
                                            />
                                        )}
                                    </Field>
                                </div>
                                <Button type="button" variant="outline" size="sm" disabled={disabled} onClick={saveCap}>
                                    {c('save')}
                                </Button>
                            </div>
                            <p className="text-xs text-text-muted">{t('aiSemanticBackfillCapHint')}</p>
                        </div>

                        <div className="flex flex-wrap items-center gap-2 border-t border-border/60 pt-3">
                            {semantic.enabled && !semantic.paused && (
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    disabled={control.pending}
                                    onClick={() => sendAction('pause')}
                                >
                                    {t('aiSemanticPause')}
                                </Button>
                            )}
                            <div className="ms-auto flex items-center gap-2">
                                {confirmClear ? (
                                    <>
                                        <span className="text-xs text-text-muted">{t('aiSemanticClearConfirm')}</span>
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="sm"
                                            className="text-danger"
                                            disabled={clear.pending}
                                            onClick={() =>
                                                clear.send({
                                                    url: '/admin/ai/semantic-search/index',
                                                    method: 'delete',
                                                    done: () => setConfirmClear(false),
                                                })
                                            }
                                        >
                                            {t('aiSemanticClearIndex')}
                                        </Button>
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="sm"
                                            onClick={() => setConfirmClear(false)}
                                        >
                                            {c('cancel')}
                                        </Button>
                                    </>
                                ) : (
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        className="text-danger"
                                        disabled={clear.pending}
                                        onClick={() => setConfirmClear(true)}
                                    >
                                        {t('aiSemanticClearIndex')}
                                    </Button>
                                )}
                            </div>
                        </div>
                    </div>
                </Disclosure>
            </div>
        </div>
    );
}
