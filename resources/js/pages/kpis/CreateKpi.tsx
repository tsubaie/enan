import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Checkbox } from '@/components/Checkbox';
import { ChoiceSelect } from '@/components/ChoiceSelect';
import { Input } from '@/components/Input';
import { Property, PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { recordField, recordTitle } from '@/components/RecordTitleField';
import { Textarea } from '@/components/Textarea';
import { EntityCreateForm } from '@/entity/adapter/EntityCreateForm';
import type { CreateApi } from '@/entity/core/types';
import { cn } from '@/lib/cn';
import { OwnerSelect } from '@/pages/tasks/TaskPickers';
import type { Assignee } from '@/pages/tasks/types';

import { DirectionToggle, UnitSelect } from './KpiDetail';
import type { Frequency } from './periods';
import { frequencies, type Direction, type ObjectiveOption, type Unit } from './types';

type Props = { api: CreateApi; people: Assignee[]; objectives: ObjectiveOption[] };

// Ported from Enan's CreateKpi (KPIS-B08): a KPI is made with its whole definition, because a
// measure with the wrong direction or cadence reads wrongly from its first reading. Readings and
// targets are added in the record, which opens as soon as the KPI exists.
export function CreateKpi({ api, people, objectives }: Props) {
    const t = useTranslations('kpis');
    const errors = useTranslations('errors');
    const common = useTranslations('common');
    const [direction, setDirection] = useState<Direction>('higher');
    const [unit, setUnit] = useState<Unit>('count');
    const [frequency, setFrequency] = useState<Frequency>('quarterly');
    const [owner, setOwner] = useState('');
    const [objective, setObjective] = useState('');
    const [reminders, setReminders] = useState(true);

    return (
        <EntityCreateForm title={t('newKpi')} action={api.action} cancel={api.cancel}>
            {(failed) => (
                <div className="grid min-w-0 gap-7">
                    <div className="grid gap-2">
                        <Input
                            name="name"
                            required={true}
                            maxLength={500}
                            autoComplete="off"
                            aria-label={t('name')}
                            aria-invalid={failed.name ? true : undefined}
                            placeholder={t('name')}
                            className={cn(recordField, 'h-auto px-2 py-1', recordTitle)}
                        />
                        {Object.keys(failed).length > 0 && (
                            <span role="alert" className="px-2 text-xs text-danger">
                                {errors('validation_failed')}
                            </span>
                        )}
                    </div>
                    <PropertySheet layout="strip">
                        <Property label={t('direction')} wide={true}>
                            <DirectionToggle name="direction" value={direction} onChange={setDirection} />
                        </Property>
                        <Property label={t('unit')}>
                            <UnitSelect name="unit" value={unit} onChange={setUnit} />
                        </Property>
                        <Property label={t('frequency')}>
                            <ChoiceSelect
                                name="frequency"
                                label={t('frequency')}
                                value={frequency}
                                items={frequencies.map((value) => ({ value, text: t(value), label: t(value) }))}
                                onChange={setFrequency}
                            />
                        </Property>
                        <Property label={t('category')}>
                            <Input name="category" maxLength={100} autoComplete="off" aria-label={t('category')} />
                        </Property>
                    </PropertySheet>
                    <PropertySheet layout="strip">
                        <Property label={t('owner')} empty={!owner}>
                            <OwnerSelect name="owner_id" value={owner} people={people} onChange={setOwner} />
                        </Property>
                        <Property label={t('reminders')}>
                            <span className="flex min-h-9 items-center gap-2 px-2.5 text-sm">
                                <Checkbox
                                    aria-label={t('remindersEnabled')}
                                    checked={reminders}
                                    onCheckedChange={setReminders}
                                />
                                {reminders && <input type="hidden" name="reminders_enabled" value="true" />}
                                {t('remindersValue')}
                            </span>
                        </Property>
                        <Property label={t('objective')} empty={!objective}>
                            <ChoiceSelect
                                name="objective_id"
                                label={t('objective')}
                                value={objective}
                                items={[
                                    { value: '', text: t('noObjective'), label: t('noObjective') },
                                    ...objectives.map((row) => ({ value: row.id, text: row.name, label: row.name })),
                                ]}
                                onChange={setObjective}
                            />
                        </Property>
                    </PropertySheet>
                    <RecordSection title={t('notes')}>
                        <Textarea
                            name="notes"
                            rows={2}
                            maxLength={50000}
                            aria-label={t('notes')}
                            placeholder={common('addValue')}
                            className={cn(recordField, 'min-h-9 resize-none px-2 leading-relaxed')}
                        />
                    </RecordSection>
                </div>
            )}
        </EntityCreateForm>
    );
}
