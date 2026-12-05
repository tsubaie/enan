import { useState } from 'react';
import { useLocale, useTranslations } from 'use-intl';

import { DatePicker } from '@/components/DatePicker';
import { Input } from '@/components/Input';
import { Property, PropertySheet } from '@/components/Property';
import { recordField, recordTitle } from '@/components/RecordTitleField';
import { EntityCreateForm } from '@/entity/adapter/EntityCreateForm';
import type { CreateApi } from '@/entity/core/types';
import { cn } from '@/lib/cn';

import { CommitteeSelect, takesWork } from '@/pages/committees/CommitteePicker';
import type { CommitteeChoice } from '@/pages/committees/types';

import { TemplateSelect, TypeSelect } from './pickers';
import { templateBody } from './templates';
import type { NoteType } from './types';

// NOTES-B01: a note is made from a title. Its type, its date (today unless changed) and a template
// to start the content from (NOTES-B27) are worth deciding at once; the rest is written in the
// record, which opens as soon as the note exists.
type Props = {
    api: CreateApi;
    today: string;
    committees: CommitteeChoice[];
    /** The committee the note starts in, when it is started from one. */
    committee?: string;
};

export function CreateNote({ api, today, committees, committee: initial = '' }: Props) {
    const t = useTranslations('notes');
    const [committee, setCommittee] = useState(
        committees.some((item) => item.id === initial && takesWork(item)) ? initial : '',
    );
    const errors = useTranslations('errors');
    const locale = useLocale();
    const [type, setType] = useState<NoteType | ''>('');
    const [date, setDate] = useState<string | null>(today);
    const [template, setTemplate] = useState('');

    return (
        <EntityCreateForm title={t('newNote')} action={api.action} cancel={api.cancel}>
            {(failed) => (
                <div className="grid min-w-0 gap-7">
                    <div className="grid gap-2">
                        <Input
                            name="title"
                            required={true}
                            maxLength={500}
                            aria-label={t('title')}
                            aria-invalid={failed.title ? true : undefined}
                            placeholder={t('title')}
                            className={cn(recordField, 'h-auto px-2 py-1', recordTitle)}
                        />
                        {failed.title && (
                            <span role="alert" className="px-2 text-xs text-danger">
                                {errors('validation_failed')}
                            </span>
                        )}
                    </div>
                    <PropertySheet layout="strip">
                        <Property label={t('type')} quiet={true} empty={!type}>
                            <TypeSelect value={type} onChange={setType} name="note_type" />
                        </Property>
                        <Property label={t('date')} quiet={true}>
                            <DatePicker
                                value={date}
                                onChange={(next) => setDate(next ?? today)}
                                today={today}
                                label={t('date')}
                                name="note_date"
                            />
                        </Property>
                        <Property label={t('committeeColumn')} quiet={true} empty={!committee}>
                            <CommitteeSelect
                                name="committee_id"
                                value={committee}
                                committees={committees}
                                onChange={setCommittee}
                            />
                        </Property>
                        <Property label={t('template')} quiet={true} empty={!template}>
                            <TemplateSelect value={template} onChange={setTemplate} label={t('template')} />
                        </Property>
                    </PropertySheet>
                    {template && <input type="hidden" name="content" value={templateBody(template, locale)} />}
                </div>
            )}
        </EntityCreateForm>
    );
}
