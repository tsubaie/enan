import { Archive, ArchiveRestore, Download } from 'lucide-react';
import { useRef } from 'react';
import { useTranslations, useLocale } from 'use-intl';

import { Button } from '@/components/Button';
import { DatePicker } from '@/components/DatePicker';
import { MarkdownField } from '@/components/markdown/MarkdownField';
import { Menu, MenuContent, MenuItem, MenuTrigger } from '@/components/Menu';
import { NoteWindow } from '@/components/NoteWindow';
import { Property, PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { RecordTitleField, recordTitle } from '@/components/RecordTitleField';
import { TagField } from '@/components/TagField';
import { useNotice } from '@/components/Toast';
import { SaveError, useAction } from '@/entity/adapter/useAction';
import { useFocus } from '@/entity/adapter/useFocus';
import type { RecordApi } from '@/entity/core/types';
import { cn } from '@/lib/cn';

import { TemplateSelect, TypeSelect } from './pickers';
import { templateBody } from './templates';
import { NOTE_TAG_LIMIT, type NotePatch, type NoteRecord } from './types';

type Props = {
    note: NoteRecord;
    today: string;
    /** NOTES-B13: the tags already in use on notes. */
    tags: string[];
    api: RecordApi<NotePatch>;
};

const EXPORTS = [
    { format: 'pdf', name: 'PDF' },
    { format: 'docx', name: 'Microsoft Word' },
] as const;

/** One write to a note outside its fields, at the revision on screen; a refusal is said in a toast. */
function useNoteAction() {
    const act = useAction('notes');
    const notice = useNotice();
    const common = useTranslations('common');
    const errors = useTranslations('errors');

    // The revision on screen is stale until the answer comes, so a second press waits for it.
    const busy = useRef(false);

    return (method: 'post' | 'delete' | 'patch', url: string, note: NoteRecord) => {
        if (busy.current) {
            return;
        }

        busy.current = true;
        void act(method, url, { revision: note.revision })
            .catch((error: unknown) =>
                notice(error instanceof SaveError && error.fields?.revision ? errors('conflict') : common('error')),
            )
            .finally(() => {
                busy.current = false;
            });
    };
}

// Ported from Enan's NoteDetail: the title as the editable heading; type and date as one strip of
// facts; the tags; then the content in its window (NoteWindow), which is where a note is read and
// written, in the record or maximized (NOTES-B28).
export function NoteDetail({ note, today, tags, api }: Props) {
    const t = useTranslations('notes');
    const common = useTranslations('common');
    const locale = useLocale();
    const act = useNoteAction();
    const [maximized, setMaximized] = useFocus('content');
    const deleted = note.deleted_at !== null;

    return (
        <div className="grid min-w-0 gap-7">
            <div className="record-hero min-w-0">
                {deleted ? (
                    <h2 tabIndex={-1} dir="auto" className={cn(recordTitle, 'plaintext px-2 outline-none')}>
                        {note.title}
                    </h2>
                ) : (
                    <RecordTitleField
                        value={note.title}
                        label={t('title')}
                        required={common('titleRequired')}
                        save={(title) => api.save({ title })}
                    />
                )}
            </div>
            <fieldset disabled={deleted} data-autosave={true} className="grid min-w-0 gap-7">
                <PropertySheet layout="strip">
                    <Property label={t('type')} quiet={true} empty={!note.note_type}>
                        <TypeSelect
                            value={note.note_type ?? ''}
                            onChange={(note_type) => api.save({ note_type: note_type || null })}
                        />
                    </Property>
                    <Property label={t('date')} quiet={true}>
                        <DatePicker
                            value={note.note_date}
                            // A note always has a date: clearing the picker leaves it as it was.
                            onChange={(note_date) => note_date && api.save({ note_date })}
                            today={today}
                            label={t('date')}
                        />
                    </Property>
                </PropertySheet>
                <RecordSection title={t('tags')}>
                    <div className="px-2">
                        <TagField
                            tags={note.tags}
                            suggestions={tags}
                            limit={NOTE_TAG_LIMIT}
                            save={(next) => api.save({ tags: next })}
                        />
                    </div>
                </RecordSection>
                <RecordSection
                    title={t('content')}
                    // NOTES-B27: an empty note can still start from a template.
                    aside={
                        !note.content &&
                        !deleted && (
                            <span className="ms-auto">
                                <TemplateSelect
                                    value=""
                                    size="sm"
                                    label={t('insertTemplate')}
                                    onChange={(id) => id && api.save({ content: templateBody(id, locale) })}
                                />
                            </span>
                        )
                    }
                >
                    <NoteWindow title={note.title} maximized={maximized} onMaximizedChange={setMaximized}>
                        {(expanded) => (
                            <MarkdownField
                                value={note.content ?? ''}
                                html={note.content_html}
                                label={t('content')}
                                placeholder={t('contentPlaceholder')}
                                readOnly={deleted}
                                toolbar={expanded}
                                toolbarEnd={
                                    <Menu>
                                        <MenuTrigger
                                            render={
                                                <Button variant="ghost" size="sm" className="h-10 gap-2 px-3 text-sm" />
                                            }
                                        >
                                            <Download className="size-4.5" aria-hidden={true} />
                                            {t('export')}
                                        </MenuTrigger>
                                        <MenuContent>
                                            {EXPORTS.map(({ format, name }) => (
                                                <MenuItem
                                                    key={format}
                                                    // NOTES-B29: the file holds what is on screen, so it waits for the save.
                                                    onClick={() =>
                                                        api.settled(() =>
                                                            window.location.assign(
                                                                `/notes/${note.id}/exports/${format}`,
                                                            ),
                                                        )
                                                    }
                                                >
                                                    {name}
                                                </MenuItem>
                                            ))}
                                        </MenuContent>
                                    </Menu>
                                }
                                save={(content) => api.save({ content })}
                                toggle={(index) => act('patch', `/notes/${note.id}/checklist-items/${index}`, note)}
                            />
                        )}
                    </NoteWindow>
                </RecordSection>
            </fieldset>
        </div>
    );
}

// NOTES-B10: archiving is done to the note as a whole, so it sits in the record's menu.
export function NoteArchiveItem({ note }: { note: NoteRecord }) {
    const t = useTranslations('notes');
    const act = useNoteAction();
    const archived = note.archived_at !== null;
    const Icon = archived ? ArchiveRestore : Archive;

    return (
        <MenuItem onClick={() => act(archived ? 'delete' : 'post', `/notes/${note.id}/archive`, note)}>
            <Icon aria-hidden={true} />
            {t(archived ? 'unarchive' : 'archive')}
        </MenuItem>
    );
}
