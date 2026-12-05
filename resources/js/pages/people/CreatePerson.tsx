import { useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Checkbox } from '@/components/Checkbox';
import { Input } from '@/components/Input';
import { Property, PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { recordField, recordTitle } from '@/components/RecordTitleField';
import { Segmented } from '@/components/Segmented';
import { Textarea } from '@/components/Textarea';
import { EntityCreateForm } from '@/entity/adapter/EntityCreateForm';
import type { CreateApi } from '@/entity/core/types';
import { cn } from '@/lib/cn';

import { kinds, type PersonKind } from './types';

// PEOPLE-B01: a person is made from a name; whether they are inside the organisation and whether
// tasks can be given to them are the two facts worth deciding at once, and a quick note can be
// written while it is fresh. Everything else is typed into the record, which opens as soon as the person exists.
export function CreatePerson({ api }: { api: CreateApi }) {
    const t = useTranslations('people');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    const name = useRef<HTMLInputElement>(null);
    const [kind, setKind] = useState<PersonKind>('external');
    const [assignable, setAssignable] = useState(false);
    // PEOPLE-I01: the reader has seen that the name is taken and asked for a second person of that name.
    const [confirmed, setConfirmed] = useState(false);

    return (
        <EntityCreateForm title={t('newPerson')} action={api.action} cancel={api.cancel}>
            {(failed) => {
                const duplicate = failed.full_name === 'duplicate';

                return (
                    <div className="grid min-w-0 gap-7">
                        <div className="grid gap-2">
                            <Input
                                ref={name}
                                name="full_name"
                                required={true}
                                maxLength={500}
                                aria-label={t('fullName')}
                                aria-invalid={failed.full_name ? true : undefined}
                                placeholder={t('fullName')}
                                className={cn(recordField, 'h-auto px-2 py-1', recordTitle)}
                                onChange={() => setConfirmed(false)}
                            />
                            {confirmed && <input type="hidden" name="confirm_duplicate" value="true" />}
                            {failed.full_name && (
                                <span role="alert" className="px-2 text-xs text-danger">
                                    {duplicate ? t('duplicateDescription') : errors('validation_failed')}
                                </span>
                            )}
                            {duplicate && (
                                <Button
                                    variant="outline"
                                    size="sm"
                                    className="ms-2 justify-self-start"
                                    onClick={() => {
                                        // The field must be in the form before the form is read.
                                        flushSync(() => setConfirmed(true));
                                        name.current?.form?.requestSubmit();
                                    }}
                                >
                                    {t('createAnyway')}
                                </Button>
                            )}
                        </div>
                        <PropertySheet layout="strip">
                            <Property label={t('kind')}>
                                <Segmented
                                    name="kind"
                                    label={t('kind')}
                                    value={kind}
                                    options={kinds.map((value) => ({ value, label: common(value) }))}
                                    // PEOPLE-B11: someone internal is usually given tasks, so the box is ticked for them; it can be cleared.
                                    onChange={(next) => {
                                        setKind(next);

                                        if (next === 'internal') {
                                            setAssignable(true);
                                        }
                                    }}
                                />
                            </Property>
                            <Property label={t('assignment')}>
                                <span className="flex min-h-9 items-center gap-3 text-sm font-light">
                                    <Checkbox
                                        aria-label={t('isAssignable')}
                                        checked={assignable}
                                        onCheckedChange={setAssignable}
                                    />
                                    {assignable && <input type="hidden" name="is_assignable" value="true" />}
                                    {t('isAssignable')}
                                </span>
                            </Property>
                        </PropertySheet>
                        <RecordSection title={t('notes')}>
                            <Textarea
                                name="notes"
                                rows={2}
                                maxLength={50000}
                                aria-label={t('notes')}
                                aria-invalid={failed.notes ? true : undefined}
                                placeholder={t('notesPlaceholder')}
                                className={cn(recordField, 'min-h-9 resize-none px-2 leading-relaxed')}
                            />
                        </RecordSection>
                    </div>
                );
            }}
        </EntityCreateForm>
    );
}
