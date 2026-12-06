import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { ChoiceSelect } from '@/components/ChoiceSelect';
import { Input } from '@/components/Input';
import { Property, PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { recordField, recordTitle } from '@/components/RecordTitleField';
import { Textarea } from '@/components/Textarea';
import { EntityCreateForm } from '@/entity/adapter/EntityCreateForm';
import type { CreateApi } from '@/entity/core/types';
import { cn } from '@/lib/cn';

import { scopes, statuses, type CommitteeScope, type CommitteeStatus } from './types';

// COMM-B01: a committee is made from a name; it starts internal and active. The form is the record
// before it exists: the same name, properties and description, in the same places.
export function CreateCommittee({ api }: { api: CreateApi }) {
    const t = useTranslations('committees');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    const [scope, setScope] = useState<CommitteeScope>('internal');
    const [status, setStatus] = useState<CommitteeStatus>('active');

    return (
        <EntityCreateForm title={t('newCommittee')} action={api.action} cancel={api.cancel}>
            {(failed) => (
                <div className="grid min-w-0 gap-7">
                    <div className="grid gap-2">
                        <Input
                            name="name"
                            required={true}
                            maxLength={500}
                            aria-label={t('name')}
                            aria-invalid={failed.name ? true : undefined}
                            placeholder={t('name')}
                            className={cn(recordField, 'h-auto px-2 py-1', recordTitle)}
                        />
                        {failed.name && (
                            <span role="alert" className="px-2 text-xs text-danger">
                                {/* COMM-I01, COMM-A04. */}
                                {failed.name === 'duplicate' ? t('duplicateName') : errors('validation_failed')}
                            </span>
                        )}
                    </div>
                    <PropertySheet layout="strip">
                        <Property label={t('scope')} quiet={true}>
                            <ChoiceSelect
                                name="scope"
                                label={t('scope')}
                                value={scope}
                                items={scopes.map((value) => ({ value, text: t(value), label: t(value) }))}
                                onChange={setScope}
                            />
                        </Property>
                        <Property label={t('status')} quiet={true}>
                            <ChoiceSelect
                                name="status"
                                label={t('status')}
                                value={status}
                                items={statuses.map((value) => ({ value, text: t(value), label: t(value) }))}
                                onChange={setStatus}
                            />
                        </Property>
                        <Property label={t('ownership')} quiet={true} empty={true}>
                            <Input
                                name="ownership"
                                maxLength={500}
                                aria-label={t('ownership')}
                                placeholder={common('addValue')}
                                className={cn(recordField, 'px-2')}
                            />
                        </Property>
                    </PropertySheet>
                    <RecordSection title={t('description')}>
                        <Textarea
                            name="description"
                            rows={2}
                            maxLength={50000}
                            aria-label={t('description')}
                            aria-invalid={failed.description ? true : undefined}
                            placeholder={t('descriptionPlaceholder')}
                            className={cn(recordField, 'min-h-9 resize-none px-2 leading-relaxed')}
                        />
                    </RecordSection>
                </div>
            )}
        </EntityCreateForm>
    );
}
