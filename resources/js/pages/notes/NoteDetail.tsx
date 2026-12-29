import { Link, router, usePage } from '@inertiajs/react';
import { Archive, ArchiveRestore, Download, FileText, CalendarDays, Landmark, Sparkles, Tags } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslations, useLocale } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import { ProposalReviewPanel } from '@/components/ai/ProposalReviewPanel';
import { useReturnTo } from '@/entity/adapter/useReturnTo';
import { Button } from '@/components/Button';
import { DatePicker } from '@/components/DatePicker';
import { MarkdownField } from '@/components/markdown/MarkdownField';
import { NoteImprovePanel } from '@/components/markdown/NoteImprovePanel';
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
import { DictateButton } from '@/layouts/voice-capture';
import { cn } from '@/lib/cn';

import { NoteTasks } from './NoteTasks';
import { CommitteeSelect } from '@/pages/committees/CommitteePicker';
import type { CommitteeChoice } from '@/pages/committees/types';

import { TemplateSelect, TypeSelect } from './pickers';
import { templateBody } from './templates';
import { type NotePatch, type NotePerson, type NoteRecord } from './types';
import { useNoteImprove, type ImproveRequest } from './useNoteImprove';
import { useNoteProposals } from './useNoteProposals';

type Props = {
    note: NoteRecord;
    today: string;
    /** NOTES-B13: the tags already in use on notes. */
    tags: string[];
    /** NOTES-B08: everyone the content can mention. */
    people: NotePerson[];
    committees: CommitteeChoice[];
    /** TASKS-B22: the tasks the note can take (loaded on demand when the attach menu opens). */
    attachable?: { id: string; title: string }[];
    api: RecordApi<NotePatch>;
};

const EXPORTS = [
    { format: 'pdf', name: 'PDF' },
    { format: 'docx', name: 'Microsoft Word' },
] as const;

const IMPROVE_PRESETS: { key: string; request: ImproveRequest }[] = [
    { key: 'aiPresetMinutes', request: { preset: 'minutes' } },
    { key: 'aiPresetCleanUp', request: { preset: 'clean_up' } },
    { key: 'aiPresetSummarize', request: { preset: 'summarize' } },
    { key: 'aiPresetTranslateAr', request: { preset: 'translate', targetLocale: 'ar' } },
    { key: 'aiPresetTranslateEn', request: { preset: 'translate', targetLocale: 'en' } },
];

function presetLabelKey(request: ImproveRequest | null): string {
    if (!request) return 'aiImprove';
    if (request.preset === 'minutes') return 'aiPresetMinutes';
    if (request.preset === 'clean_up') return 'aiPresetCleanUp';
    if (request.preset === 'summarize') return 'aiPresetSummarize';
    if (request.targetLocale === 'ar') return 'aiPresetTranslateAr';
    if (request.targetLocale === 'en') return 'aiPresetTranslateEn';
    return 'aiPresetTranslate';
}

/** One write to a note outside its fields, at the revision on screen; a refusal is said in a toast. */
function useNoteAction() {
    const act = useAction('notes');
    const notice = useNotice();
    const common = useTranslations('common');
    const errors = useTranslations('errors');

    // The revision on screen is stale until the answer comes, so a second press waits for it.
    const busy = useRef(false);

    return (method: 'post' | 'delete' | 'patch', url: string, revision: number) => {
        if (busy.current) {
            return;
        }

        busy.current = true;
        void act(method, url, { revision })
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
export function NoteDetail({ note, today, tags, people, committees, attachable, api }: Props) {
    const returnTo = useReturnTo(note.title);
    const t = useTranslations('notes');
    const common = useTranslations('common');
    const locale = useLocale();
    const act = useNoteAction();
    const write = useAction('notes');
    const notice = useNotice();
    const [maximized, setMaximized] = useFocus('content');
    const deleted = note.deleted_at !== null;
    const lockedMeta = deleted || note.can_edit === false;
    const aiEnabled = usePage().props.ai_enabled === true;
    const flushRef = useRef<(() => string) | null>(null);
    const [draftDirty, setDraftDirty] = useState(false);
    const flushDraft = useCallback(() => flushRef.current?.() ?? null, []);
    const improve = useNoteImprove(note, api, flushDraft, draftDirty);
    const proposals = useNoteProposals(note, api, flushDraft, draftDirty, aiEnabled);

    const improveMenu = (inToolbar: boolean) =>
        aiEnabled &&
        !deleted &&
        !improve.open &&
        !proposals.open && (
            <Menu>
                <MenuTrigger
                    render={
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            aria-label={t('aiImprove')}
                            title={t('aiImprove')}
                            className={cn('h-9 gap-1.5 px-2.5 text-sm', inToolbar && 'handheld:h-11 handheld:min-w-11')}
                            disabled={improve.streaming || improve.applying || proposals.loading}
                        />
                    }
                >
                    <Sparkles className="size-4 text-accent" aria-hidden={true} />
                    {inToolbar ? (
                        // The expanded view's row holds three controls: a narrow phone has room for a
                        // shorter name, and the narrowest for the icon alone.
                        <>
                            <span className="max-[429.98px]:hidden">{t('aiImprove')}</span>
                            <span className="max-[359.98px]:hidden min-[430px]:hidden">{t('aiImproveShort')}</span>
                        </>
                    ) : (
                        t('aiImprove')
                    )}
                </MenuTrigger>
                <MenuContent>
                    {IMPROVE_PRESETS.map(({ key, request }) => (
                        <MenuItem key={key} onClick={() => improve.start(request)}>
                            {t(key as never)}
                        </MenuItem>
                    ))}
                    {!lockedMeta && (
                        <>
                            <div role="separator" className="my-1 h-px bg-border/70" />
                            <MenuItem onClick={() => proposals.draft('extract_tasks_and_decisions')}>
                                {t('aiExtractTasksDecisions')}
                            </MenuItem>
                            <MenuItem onClick={() => proposals.draft('suggest_tags')}>{t('aiSuggestTags')}</MenuItem>
                        </>
                    )}
                </MenuContent>
            </Menu>
        );

    const insertDictationRef = useRef<((transcript: string) => void) | null>(null);
    insertDictationRef.current = (transcript: string) => {
        const trimmed = transcript.trim();
        if (!trimmed) {
            return;
        }
        const current = flushDraft() ?? note.content ?? '';
        const next = current.trim() ? `${current.trimEnd()}\n\n${trimmed}` : trimmed;
        api.save({ content: next });
        notice(t('dictatedAdded'));
    };

    useEffect(
        () => () => {
            insertDictationRef.current = null;
        },
        [],
    );

    const handleInsertDictation = useCallback((transcript: string) => {
        insertDictationRef.current?.(transcript);
    }, []);

    const dictateButton = !lockedMeta && (
        <DictateButton
            target={{ type: 'note', id: note.id, label: note.title }}
            defaultMode="transcript"
            onInsertTranscript={handleInsertDictation}
            className="h-9 gap-1.5 px-2.5 text-sm"
        />
    );

    const pendingSuggestionsButton = aiEnabled && !lockedMeta && !proposals.open && proposals.pendingCount > 0 && (
        <Button type="button" variant="outline" size="sm" onClick={() => proposals.setOpen(true)}>
            <Sparkles className="size-3.5 text-accent" aria-hidden={true} />
            {t('aiPendingSuggestions', { count: proposals.pendingCount })}
        </Button>
    );

    const improvePanel = improve.open && (
        <NoteImprovePanel
            presetLabel={t(presetLabelKey(improve.request) as never)}
            original={improve.sourceContent}
            originalHtml={improve.sourceHtml}
            proposed={improve.proposed}
            proposedHtml={improve.proposedHtml}
            onProposedChange={improve.onProposedChange}
            streaming={improve.streaming}
            complete={improve.complete}
            stale={improve.stale}
            error={improve.error}
            applying={improve.applying}
            mode={improve.mode}
            onModeChange={improve.onModeChange}
            participants={improve.participants}
            participantsChecking={improve.participantsChecking}
            confirmedParticipants={improve.confirmedParticipants}
            onConfirmedParticipantsChange={improve.setConfirmedParticipants}
            onApply={() => void improve.apply()}
            onRegenerate={improve.regenerate}
            onDiscard={improve.discard}
            extraAction={
                !lockedMeta && improve.request?.preset === 'minutes' && improve.complete && !improve.streaming ? (
                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        disabled={proposals.loading}
                        onClick={() => proposals.draft('minutes_follow_ups')}
                    >
                        <Sparkles className="size-3.5 text-accent" aria-hidden={true} />
                        {t('aiExtractMinutesFollowUps')}
                    </Button>
                ) : undefined
            }
        />
    );

    const proposalsPanel = proposals.open && (
        <ProposalReviewPanel
            title={
                proposals.mode === 'suggest_tags'
                    ? t('aiSuggestTags')
                    : proposals.mode === 'minutes_follow_ups'
                      ? t('aiExtractMinutesFollowUps')
                      : t('aiExtractTasksDecisions')
            }
            today={today}
            proposals={proposals.proposals}
            selectedIds={proposals.selectedIds}
            people={people}
            committees={committees}
            availableTags={tags}
            loading={proposals.loading}
            committing={proposals.committing}
            stale={proposals.stale}
            error={proposals.error}
            onToggleSelect={proposals.toggleSelect}
            onSelectAll={proposals.selectAll}
            onUpdatePayload={proposals.updatePayload}
            onDismiss={(id) => void proposals.dismiss(id)}
            onCommit={() => void proposals.commit()}
            onRedraft={proposals.redraft}
            onSaveForLater={proposals.saveForLater}
        />
    );

    return (
        <div className="grid min-w-0 gap-7">
            <div className="record-hero min-w-0">
                {lockedMeta ? (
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
            <fieldset disabled={lockedMeta} data-autosave={true} className="grid min-w-0 gap-7">
                <PropertySheet>
                    <Property icon={FileText} label={t('type')} quiet={true} empty={!note.note_type}>
                        <TypeSelect
                            value={note.note_type ?? ''}
                            onChange={(note_type) => api.save({ note_type: note_type || null })}
                        />
                    </Property>
                    <Property icon={CalendarDays} label={t('date')} quiet={true}>
                        <DatePicker
                            value={note.note_date}
                            // A note always has a date: clearing the picker leaves it as it was.
                            onChange={(note_date) => note_date && api.save({ note_date })}
                            today={today}
                            label={t('date')}
                        />
                    </Property>
                    <Property icon={Landmark} label={t('committeeColumn')} quiet={true} empty={!note.committee}>
                        <CommitteeSelect
                            value={note.committee?.id ?? ''}
                            current={note.committee}
                            committees={committees}
                            onChange={(committee) => api.save({ committee_id: committee || null })}
                        />
                    </Property>
                    <Property icon={Tags} label={t('tags')} quiet={true} empty={note.tags.length === 0}>
                        <div className="px-2">
                            <TagField tags={note.tags} suggestions={tags} save={(next) => api.save({ tags: next })} />
                        </div>
                    </Property>
                </PropertySheet>
            </fieldset>
            <RecordSection
                title={t('content')}
                // NOTES-B27: an empty note can still start from a template; AI-B05: Improve menu when AI is enabled.
                aside={
                    !deleted && (
                        <span className="ms-auto flex items-center gap-1.5">
                            {!note.content && (
                                <TemplateSelect
                                    value=""
                                    size="sm"
                                    label={t('insertTemplate')}
                                    onChange={(id) => id && api.save({ content: templateBody(id, locale) })}
                                />
                            )}
                            {pendingSuggestionsButton}
                            {dictateButton}
                            {(Boolean(note.content) || draftDirty) && improveMenu(false)}
                        </span>
                    )
                }
            >
                {!maximized && improvePanel}
                {!maximized && proposalsPanel}
                <NoteWindow title={note.title} maximized={maximized} onMaximizedChange={setMaximized}>
                    {(expanded) => (
                        <>
                            {expanded && (improvePanel || proposalsPanel) && (
                                <div className="grid gap-3 p-4 pb-0">
                                    {improvePanel}
                                    {proposalsPanel}
                                </div>
                            )}
                            <MarkdownField
                                value={note.content ?? ''}
                                html={note.content_html}
                                label={t('content')}
                                placeholder={t('contentPlaceholder')}
                                readOnly={deleted}
                                toolbar={expanded}
                                flushRef={flushRef}
                                onDirtyChange={setDraftDirty}
                                mentions={{
                                    people,
                                    add: lockedMeta
                                        ? undefined
                                        : (full_name) =>
                                              write('post', `/notes/${note.id}/people`, { full_name })
                                                  // The next @ offers the person just added.
                                                  .then(() => router.reload({ only: ['people'] }))
                                                  .catch((error: unknown) => {
                                                      notice(common('error'));

                                                      throw error;
                                                  }),
                                }}
                                toolbarEnd={
                                    <div className="flex items-center gap-1 max-md:gap-2">
                                        {improveMenu(true)}
                                        <Menu>
                                            <MenuTrigger
                                                render={
                                                    <Button
                                                        variant="ghost"
                                                        size="sm"
                                                        className="h-10 gap-2 px-3 text-sm handheld:h-11"
                                                    />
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
                                    </div>
                                }
                                save={(content) => api.save({ content })}
                                toggle={(index) =>
                                    api.settled(() =>
                                        act('patch', `/notes/${note.id}/checklist-items/${index}`, api.revision()),
                                    )
                                }
                            />
                        </>
                    )}
                </NoteWindow>
            </RecordSection>
            <NoteTasks note={note} attachable={attachable} />
            {note.participants.length > 0 && (
                <RecordSection title={t('participants')} ruled={true}>
                    {/* NOTES-B08: there is no editor here; the people are the ones the content mentions. */}
                    <ul className="flex min-w-0 flex-wrap gap-1.5 px-2">
                        {note.participants.map((person) => (
                            <li key={person.id} className="min-w-0">
                                <Link
                                    href={returnTo(`/people?panel=${person.id}`)}
                                    className="inline-flex max-w-full items-center gap-1.5 rounded-full border border-border/60 py-0.5 ps-0.5 pe-2.5 text-xs outline-none hover:bg-text/8 focus-visible:ring-3 focus-visible:ring-ring/50 pointer-coarse:min-h-9"
                                >
                                    <Avatar
                                        name={person.full_name}
                                        hue={person.color_hue}
                                        letters={person.initials}
                                        size="xs"
                                    />
                                    <bdi className="truncate">{person.full_name}</bdi>
                                </Link>
                            </li>
                        ))}
                    </ul>
                </RecordSection>
            )}
        </div>
    );
}

// NOTES-B10: archiving is done to the note as a whole, so it sits in the record's menu.
export function NoteArchiveItem({ note, api }: { note: NoteRecord; api: RecordApi<NotePatch> }) {
    const t = useTranslations('notes');
    const act = useNoteAction();

    if (note.can_edit === false) {
        return null;
    }

    const archived = note.archived_at !== null;
    const Icon = archived ? ArchiveRestore : Archive;

    return (
        <MenuItem
            onClick={() =>
                api.settled(() => act(archived ? 'delete' : 'post', `/notes/${note.id}/archive`, api.revision()))
            }
        >
            <Icon aria-hidden={true} />
            {t(archived ? 'unarchive' : 'archive')}
        </MenuItem>
    );
}
