import { Head } from '@inertiajs/react';
import { RotateCcw } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useFormatter, useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { RecordSection } from '@/components/RecordSection';
import { adminLayout } from '@/layouts/AdminLayout';

import { PercentInput, useSaveSetting } from './setting-controls';
import { inOrder, isBands, type Band, type Direction } from './thresholds';
import { settingOf, type Setting } from './types';

type Status = 'on_target' | 'near_target' | 'off_target';
type Edge = keyof Band;

const EXAMPLE_TARGET = 100;
const chip: Record<Status, string> = {
    on_target: 'bg-success-soft text-status-good-ink',
    near_target: 'bg-warning-soft text-status-warn-ink',
    off_target: 'bg-danger-soft text-status-bad-ink',
};
const dot: Record<Status, string> = {
    on_target: 'bg-status-good',
    near_target: 'bg-status-warn',
    off_target: 'bg-status-bad',
};

// ADMIN-B09, ported from Enan's ThresholdsSection: where each KPI status begins, as a percentage of
// the target, one card for each direction, with a worked example that follows what is typed.
export default function Objectives({ settings }: { settings: Setting[] }) {
    const t = useTranslations('admin');
    const { save, refusal } = useSaveSetting();
    const setting = settingOf(settings, 'kpis.status_thresholds');
    const [drafts, setDrafts] = useState<Partial<Record<string, number>>>({});
    const [seen, setSeen] = useState(setting.value);

    if (seen !== setting.value) {
        setSeen(setting.value);
        setDrafts({});
    }

    if (!isBands(setting.value)) {
        return null;
    }

    const bands = setting.value;
    const card = (direction: Direction) => (
        <DirectionCard
            direction={direction}
            band={{
                on: drafts[`${direction}-on`] ?? bands[direction].on,
                near: drafts[`${direction}-near`] ?? bands[direction].near,
            }}
            field={(edge, status) => (
                <PercentInput
                    label={t('thresholdField', {
                        direction: t(direction === 'higher' ? 'thresholdHigher' : 'thresholdLower'),
                        status: t(status === 'on_target' ? 'thresholdOnStart' : 'thresholdNearStart'),
                    })}
                    value={bands[direction][edge]}
                    onDraft={(ratio) =>
                        setDrafts((current) => ({ ...current, [`${direction}-${edge}`]: ratio ?? undefined }))
                    }
                    commit={(ratio) =>
                        save({
                            key: setting.key,
                            value: { ...bands, [direction]: { ...bands[direction], [edge]: ratio } },
                        })
                    }
                />
            )}
        />
    );

    return (
        <>
            <Head title={t('objectives')} />
            <div className="grid gap-2">
                {refusal}
                <RecordSection
                    title={t('settingsKpis')}
                    aside={
                        JSON.stringify(setting.value) !== JSON.stringify(setting.default) && (
                            <Button
                                variant="ghost"
                                size="sm"
                                aria-label={t('resetNamed', { name: t('settingsKpis') })}
                                className="text-text-muted hover:text-text"
                                onClick={() => save({ key: setting.key, value: setting.default })}
                            >
                                <RotateCcw className="size-3.5" aria-hidden={true} />
                                {t('reset')}
                            </Button>
                        )
                    }
                >
                    <p className="px-1 text-sm font-light text-text-muted">{t('settingsKpisHelp')}</p>
                    <div className="grid gap-3">
                        {card('higher')}
                        {card('lower')}
                    </div>
                </RecordSection>
            </div>
        </>
    );
}

Objectives.layout = adminLayout;

function DirectionCard({
    direction,
    band,
    field,
}: {
    direction: Direction;
    band: Band;
    field: (edge: Edge, status: Status) => ReactNode;
}) {
    const t = useTranslations('admin');
    const kpis = useTranslations('kpis');
    const format = useFormatter();
    const share = (ratio: number) =>
        format.number(Math.round(ratio * 10000) / 10000, { style: 'percent', maximumFractionDigits: 1 });
    const reading = (ratio: number) => format.number(Math.round(ratio * EXAMPLE_TARGET * 100) / 100);
    const parts = {
        lead: (chunks: ReactNode) => <span className="text-text-muted">{chunks}</span>,
        tail: (chunks: ReactNode) => <span>{chunks}</span>,
    };
    const fixed = () => (
        <span className="flex items-center gap-2">
            <span dir="ltr" className="flex h-8 w-24 items-center px-2.5 text-start tabular-nums">
                {String(Math.round(band.near * 1000) / 10)}
            </span>
            <span className="text-sm font-light text-text-muted">%</span>
        </span>
    );
    const higher = direction === 'higher';
    const rules: { status: Status; rule: ReactNode }[] = [
        {
            status: 'on_target',
            rule: t.rich(higher ? 'thresholdHigherOn' : 'thresholdLowerOn', {
                ...parts,
                field: () => field('on', 'on_target'),
            }),
        },
        {
            status: 'near_target',
            rule: t.rich(higher ? 'thresholdHigherNear' : 'thresholdLowerNear', {
                ...parts,
                field: () => field('near', 'near_target'),
                upper: share(band.on),
                lower: share(band.on),
            }),
        },
        {
            status: 'off_target',
            rule: t.rich(higher ? 'thresholdHigherOff' : 'thresholdLowerOff', { ...parts, field: fixed }),
        },
    ];
    const names = {
        onName: kpis('on_target'),
        nearName: kpis('near_target'),
        offName: kpis('off_target'),
    };

    return (
        <div className="grid content-start gap-3 rounded-xl border bg-bg/50 p-3">
            <h4 className="text-sm font-medium">{t(higher ? 'thresholdHigher' : 'thresholdLower')}</h4>
            <ul className="grid grid-cols-[minmax(3rem,auto)_auto_minmax(0,1fr)] gap-x-2 gap-y-3 sm:grid-cols-[10rem_minmax(3.5rem,auto)_auto_minmax(0,1fr)] sm:gap-x-3 sm:gap-y-2">
                {rules.map(({ status, rule }) => (
                    <li key={status} className="col-span-full grid grid-cols-subgrid items-center gap-y-1.5 sm:min-h-9">
                        <span
                            className={`col-span-full inline-flex h-6 w-40 items-center gap-1.5 justify-self-start rounded-full px-2.5 text-xs sm:col-span-1 sm:w-full ${chip[status]}`}
                        >
                            <span aria-hidden={true} className={`size-2 shrink-0 rounded-full ${dot[status]}`} />
                            <span className="truncate">{kpis(status)}</span>
                        </span>
                        <span className="contents text-sm font-light">{rule}</span>
                    </li>
                ))}
            </ul>
            {inOrder(direction, band) ? (
                <p className="border-t pt-2 text-xs/5 font-light text-text-muted" role="status">
                    {t(higher ? 'thresholdExampleHigher' : 'thresholdExampleLower', {
                        target: format.number(EXAMPLE_TARGET),
                        on: reading(band.on),
                        near: reading(band.near),
                        ...names,
                    })}
                </p>
            ) : (
                <p className="border-t pt-2 text-xs/5 text-status-bad-ink" role="alert">
                    {t(higher ? 'thresholdOrderHigher' : 'thresholdOrderLower', names)}
                </p>
            )}
        </div>
    );
}
