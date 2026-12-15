import { Head } from '@inertiajs/react';
import { Plus } from 'lucide-react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Checkbox } from '@/components/Checkbox';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Input } from '@/components/Input';
import { Textarea } from '@/components/Textarea';
import { adminLayout } from '@/layouts/AdminLayout';

import { templates as builtInTemplates } from '../notes/templates';
import { settingOf, type Setting } from './types';
import { useWrite } from './write';

// A text left empty is saved as null, or not at all.
type Texts = { en?: string | null; ar?: string | null };
type NoteType = { id: string; labels: Texts; enabled: boolean };
type NoteTemplate = NoteType & { body: Texts };

// The types and templates Notes is built with, in both languages: what the editors start from
// until an administrator saves a list of their own.
const builtInTypes: NoteType[] = [
    { id: 'board_meeting', labels: { en: 'Board meeting', ar: 'اجتماع مجلس' }, enabled: true },
    { id: 'executive_meeting', labels: { en: 'Executive meeting', ar: 'اجتماع تنفيذي' }, enabled: true },
    { id: 'sector_meeting', labels: { en: 'Sector meeting', ar: 'اجتماع قطاع' }, enabled: true },
    { id: 'one_on_one', labels: { en: 'One-on-one', ar: 'لقاء ثنائي' }, enabled: true },
    { id: 'personal', labels: { en: 'Personal', ar: 'شخصية' }, enabled: true },
    { id: 'other', labels: { en: 'Other', ar: 'أخرى' }, enabled: true },
];
const templateLabels: Record<string, Texts> = {
    meeting: { en: 'Meeting', ar: 'اجتماع' },
    one_on_one: { en: 'One-on-one', ar: 'لقاء فردي' },
};

function saved<T>(setting: Setting, otherwise: T[]): T[] {
    return Array.isArray(setting.value) && setting.value.length > 0 ? (setting.value as T[]) : otherwise;
}

// ADMIN-B08 and ADMIN-B30, ported from Enan's NoteTypesAdmin and NoteTemplatesAdmin: the types a
// note can carry and the templates a note can start from.
export default function Notes({ settings }: { settings: Setting[] }) {
    const t = useTranslations('admin');
    const defaultType = settingOf(settings, 'notes.default_type').value;

    return (
        <>
            <Head title={t('notes')} />
            <div className="grid w-full gap-10">
                <div className="grid gap-3">
                    <div className="px-1">
                        <h2 className="text-sm font-semibold text-text">{t('noteTypesTitle')}</h2>
                        <p className="mt-0.5 text-sm text-text-muted">{t('noteTypesDescription')}</p>
                    </div>
                    <TypesForm
                        initial={saved(settingOf(settings, 'notes.types'), builtInTypes)}
                        initialDefault={typeof defaultType === 'string' ? defaultType : ''}
                    />
                </div>
                <div className="grid gap-3">
                    <div className="px-1">
                        <h2 className="text-sm font-semibold text-text">{t('noteTemplatesTitle')}</h2>
                        <p className="mt-0.5 text-sm text-text-muted">{t('noteTemplatesDescription')}</p>
                    </div>
                    <TemplatesForm
                        initial={saved(
                            settingOf(settings, 'notes.templates'),
                            builtInTemplates.map((template) => ({
                                id: template.id,
                                labels: templateLabels[template.id] ?? { en: template.id, ar: template.id },
                                body: { ...template.body },
                                enabled: true,
                            })),
                        )}
                    />
                </div>
            </div>
        </>
    );
}

Notes.layout = adminLayout;

/** One list is one setting, saved whole with its Save button. */
function useListSave() {
    const c = useTranslations('common');
    const errors = useTranslations('errors');
    const { send, pending, errors: failed } = useWrite();
    const [done, setDone] = useState(false);
    const save = (key: string, value: unknown, then?: () => void) => {
        setDone(false);
        send({
            url: '/admin/settings',
            method: 'patch',
            data: { key, value },
            done: () => {
                setDone(true);
                then?.();
            },
        });
    };
    const bar = (label: string, onSave: () => void) => (
        <>
            {Object.keys(failed).length > 0 && <ErrorPanel>{errors('validation_failed')}</ErrorPanel>}
            <div className="flex items-center gap-3">
                <Button size="sm" className="h-8 rounded-full px-4 text-xs" onClick={onSave} disabled={pending}>
                    {label}
                </Button>
                {done && !pending && (
                    <span role="status" className="text-xs font-medium text-success">
                        {c('saved')}
                    </span>
                )}
            </div>
        </>
    );

    return { save, bar };
}

function TypesForm({ initial, initialDefault }: { initial: NoteType[]; initialDefault: string }) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const [types, setTypes] = useState(initial);
    const [defaultType, setDefaultType] = useState(initialDefault);
    const { save, bar } = useListSave();
    const update = (index: number, patch: Partial<NoteType>) =>
        setTypes((current) => current.map((type, i) => (i === index ? { ...type, ...patch } : type)));
    const setLabel = (index: number, type: NoteType, locale: keyof Texts, value: string) =>
        update(index, { labels: { ...type.labels, [locale]: value } });

    return (
        <div className="grid gap-4">
            <div className="entity-surface @container overflow-x-auto rounded-2xl border border-border/60 bg-bg/50">
                <table className="w-full text-sm">
                    <thead className="@max-xl:sr-only border-b border-text/[0.06] bg-text/[0.02] text-start text-sm font-medium text-text-muted">
                        <tr>
                            <th className="px-4 py-2.5 text-start">{t('typeId')}</th>
                            <th className="px-3 py-2.5 text-start">{t('labelEn')}</th>
                            <th className="px-3 py-2.5 text-start">{t('labelAr')}</th>
                            <th className="px-3 py-2.5 text-start">{t('enabled')}</th>
                            <th className="px-4 py-2.5 text-start">{t('defaultType')}</th>
                        </tr>
                    </thead>
                    <tbody className="divide-y divide-text/[0.06]">
                        {types.map((type, index) => (
                            <tr
                                key={type.id}
                                className="@max-xl:grid @max-xl:grid-cols-2 @max-xl:py-2 transition-colors hover:bg-text/[0.02]"
                            >
                                <td className="@max-xl:col-span-full px-4 py-2.5 font-mono text-sm text-text-muted">
                                    <bdi dir="ltr">{type.id}</bdi>
                                </td>
                                <td className="px-3 py-2">
                                    <span aria-hidden="true" className="mb-1 block text-sm text-text-muted @xl:hidden">
                                        {t('labelEn')}
                                    </span>
                                    <Input
                                        aria-label={`${t('labelEn')} ${type.id}`}
                                        value={type.labels.en ?? ''}
                                        onChange={(event) => setLabel(index, type, 'en', event.target.value)}
                                    />
                                </td>
                                <td className="px-3 py-2">
                                    <span aria-hidden="true" className="mb-1 block text-sm text-text-muted @xl:hidden">
                                        {t('labelAr')}
                                    </span>
                                    <Input
                                        dir="rtl"
                                        aria-label={`${t('labelAr')} ${type.id}`}
                                        value={type.labels.ar ?? ''}
                                        onChange={(event) => setLabel(index, type, 'ar', event.target.value)}
                                    />
                                </td>
                                <td className="px-3 py-2">
                                    <span aria-hidden="true" className="mb-1 block text-sm text-text-muted @xl:hidden">
                                        {t('enabled')}
                                    </span>
                                    <Checkbox
                                        aria-label={`${t('enabled')} ${type.id}`}
                                        checked={type.enabled}
                                        onCheckedChange={(checked) => update(index, { enabled: checked })}
                                    />
                                </td>
                                <td className="px-4 py-2">
                                    <span aria-hidden="true" className="mb-1 block text-sm text-text-muted @xl:hidden">
                                        {t('defaultType')}
                                    </span>
                                    <input
                                        type="radio"
                                        name="defaultType"
                                        aria-label={`${t('defaultType')} ${type.id}`}
                                        checked={defaultType === type.id}
                                        disabled={!type.enabled}
                                        onChange={() => setDefaultType(type.id)}
                                    />
                                </td>
                            </tr>
                        ))}
                    </tbody>
                </table>
            </div>
            <AddEntryForm
                names={{ id: t('typeId'), en: t('labelEn'), ar: t('labelAr'), add: t('addType') }}
                taken={types.map((type) => type.id)}
                onAdd={(id, labels) => setTypes((current) => [...current, { id, labels, enabled: true }])}
            />
            <label className="flex items-center gap-2 text-sm">
                <Checkbox checked={defaultType === ''} onCheckedChange={(checked) => checked && setDefaultType('')} />
                {t('noDefault')}
            </label>
            {bar(c('save'), () =>
                // The default is saved after the list, and only while its type is still offered.
                save('notes.types', types, () =>
                    save(
                        'notes.default_type',
                        types.some((type) => type.enabled && type.id === defaultType) ? defaultType : null,
                    ),
                ),
            )}
        </div>
    );
}

function TemplatesForm({ initial }: { initial: NoteTemplate[] }) {
    const t = useTranslations('admin');
    const [templates, setTemplates] = useState(initial);
    const { save, bar } = useListSave();
    const update = (index: number, patch: Partial<NoteTemplate>) =>
        setTemplates((current) => current.map((template, i) => (i === index ? { ...template, ...patch } : template)));

    return (
        <div className="grid gap-4">
            <div className="grid gap-4">
                {templates.map((template, index) => {
                    const text = (field: 'labels' | 'body', locale: keyof Texts, value: string) =>
                        update(index, { [field]: { ...template[field], [locale]: value } });

                    return (
                        <fieldset
                            key={template.id}
                            className="entity-surface grid gap-3 rounded-2xl border border-border/60 bg-bg/50 p-4"
                        >
                            <div className="flex flex-wrap items-center justify-between gap-3 border-b border-text/[0.06] pb-2.5">
                                <legend className="rounded-full bg-text/[0.06] px-2.5 py-0.5 font-mono text-sm text-text-muted">
                                    {template.id}
                                </legend>
                                <label className="flex cursor-pointer items-center gap-2 text-sm font-medium text-text-muted">
                                    <Checkbox
                                        aria-label={`${t('enabled')} ${template.id}`}
                                        checked={template.enabled}
                                        onCheckedChange={(checked) => update(index, { enabled: checked })}
                                    />
                                    {t('enabled')}
                                </label>
                            </div>
                            <div className="grid gap-2 md:grid-cols-2">
                                <Input
                                    aria-label={`${t('labelEn')} ${template.id}`}
                                    value={template.labels.en ?? ''}
                                    onChange={(event) => text('labels', 'en', event.target.value)}
                                />
                                <Input
                                    dir="rtl"
                                    aria-label={`${t('labelAr')} ${template.id}`}
                                    value={template.labels.ar ?? ''}
                                    onChange={(event) => text('labels', 'ar', event.target.value)}
                                />
                                <Textarea
                                    aria-label={`${t('bodyEn')} ${template.id}`}
                                    className="min-h-40 font-mono text-xs"
                                    value={template.body.en ?? ''}
                                    onChange={(event) => text('body', 'en', event.target.value)}
                                />
                                <Textarea
                                    dir="rtl"
                                    aria-label={`${t('bodyAr')} ${template.id}`}
                                    className="min-h-40 font-mono text-xs"
                                    value={template.body.ar ?? ''}
                                    onChange={(event) => text('body', 'ar', event.target.value)}
                                />
                            </div>
                        </fieldset>
                    );
                })}
            </div>
            <AddEntryForm
                names={{
                    id: t('templateId'),
                    en: t('templateLabelEn'),
                    ar: t('templateLabelAr'),
                    add: t('addTemplate'),
                }}
                taken={templates.map((template) => template.id)}
                onAdd={(id, labels) =>
                    setTemplates((current) => [...current, { id, labels, body: { en: '', ar: '' }, enabled: true }])
                }
            />
            {bar(t('saveTemplates'), () => save('notes.templates', templates))}
        </div>
    );
}

/** ADMIN-B08: an entry is added by a lowercase identifier nothing else uses and a label in each language. */
export function AddEntryForm({
    names,
    taken,
    onAdd,
}: {
    names: { id: string; en: string; ar: string; add: string };
    taken: string[];
    onAdd: (id: string, labels: Texts) => void;
}) {
    const [id, setId] = useState('');
    const [labelEn, setLabelEn] = useState('');
    const [labelAr, setLabelAr] = useState('');
    const valid = /^[a-z][a-z0-9_]{0,49}$/u.test(id) && !taken.includes(id) && labelEn.trim() && labelAr.trim();

    return (
        // oxlint-disable-next-line react/forbid-elements -- This only adds an entry to the local settings draft.
        <form
            className="flex flex-wrap items-end gap-2 rounded-2xl border border-dashed border-border/60 bg-text/[0.02] p-3"
            onSubmit={(event) => {
                event.preventDefault();

                if (!valid) {
                    return;
                }

                onAdd(id, { en: labelEn.trim(), ar: labelAr.trim() });
                setId('');
                setLabelEn('');
                setLabelAr('');
            }}
        >
            <Input
                aria-label={names.id}
                placeholder={names.id}
                value={id}
                className="w-40"
                onChange={(event) => setId(event.target.value.trim().toLowerCase())}
            />
            <Input
                aria-label={names.en}
                placeholder={names.en}
                value={labelEn}
                className="w-44"
                onChange={(event) => setLabelEn(event.target.value)}
            />
            <Input
                dir="rtl"
                aria-label={names.ar}
                placeholder={names.ar}
                value={labelAr}
                className="w-44"
                onChange={(event) => setLabelAr(event.target.value)}
            />
            <Button type="submit" size="sm" className="create-action h-10 text-sm" disabled={!valid}>
                <Plus className="size-4" aria-hidden={true} />
                <span>{names.add}</span>
            </Button>
        </form>
    );
}
