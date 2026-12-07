import { Link } from '@inertiajs/react';
import { ChevronRight, NotebookPen, Plus } from 'lucide-react';
import { useFormatter, useTranslations } from 'use-intl';

import { ChoiceSelect } from '@/components/ChoiceSelect';
import { Property, PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { RecordTextField } from '@/components/RecordTextField';
import { RecordTitleField, recordTitle } from '@/components/RecordTitleField';
import { TextValue } from '@/components/TextValue';
import { useNotice } from '@/components/Toast';
import { useAction } from '@/entity/adapter/useAction';
import type { RecordApi } from '@/entity/core/types';
import { cn } from '@/lib/cn';
import { usePlainDate } from '@/lib/format';
import { LinkedTasks } from '@/pages/tasks/LinkedTasks';

import { scopes, statuses, type CommitteePatch, type CommitteeRecord, type LinkedActivity } from './types';

type Props = {
    committee: CommitteeRecord;
    today: string;
    api: RecordApi<CommitteePatch>;
};

const quietLink =
    'inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-xs font-normal text-text-muted outline-none transition-colors hover:bg-text/8 hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50';

// COMM-B03: the committee's name and shared property sheet lead; tasks, notes and activity flow
// naturally underneath—no tabs—using the shared frosted sheet pattern across every module.
export function CommitteeDetail({ committee, today, api }: Props) {
    const t = useTranslations('committees');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    const tasks = useTranslations('tasks');
    const notes = useTranslations('notes');
    const act = useAction('committees');
    const notice = useNotice();
    const date = usePlainDate();
    const deleted = committee.deleted_at !== null;
    const readOnly = deleted || committee.can_edit === false;
    // COMM-B03: a committee that is archived or in the trash takes no new work.
    const open = !deleted && committee.status === 'active';

    const addTask = (title: string) =>
        act('post', `/committees/${committee.id}/tasks`, { title }).then(
            () => true,
            () => {
                notice(common('error'));

                return false;
            },
        );

    return (
        <div className="grid min-w-0 gap-7">
            <div className="record-hero min-w-0">
                {readOnly ? (
                    <h2 tabIndex={-1} dir="auto" className={cn(recordTitle, 'plaintext px-2 outline-none')}>
                        {committee.name}
                    </h2>
                ) : (
                    <RecordTitleField
                        value={committee.name}
                        label={t('name')}
                        required={common('nameRequired')}
                        save={(name) => api.save({ name })}
                    />
                )}
                {api.errors.name && (
                    <span role="alert" className="px-2 text-xs text-danger">
                        {api.errors.name === 'duplicate' ? t('duplicateName') : errors('validation_failed')}
                    </span>
                )}
            </div>
            <fieldset disabled={readOnly} data-autosave={true} className="grid min-w-0">
                <PropertySheet>
                    <Property label={t('scope')} quiet={true}>
                        <ChoiceSelect
                            label={t('scope')}
                            value={committee.scope}
                            items={scopes.map((value) => ({ value, text: t(value), label: t(value) }))}
                            onChange={(scope) => api.save({ scope })}
                        />
                    </Property>
                    <Property label={t('status')} quiet={true}>
                        <ChoiceSelect
                            label={t('status')}
                            value={committee.status}
                            items={statuses.map((value) => ({ value, text: t(value), label: t(value) }))}
                            onChange={(status) => api.save({ status })}
                        />
                    </Property>
                    <Property label={t('ownership')} quiet={true} empty={!committee.ownership}>
                        <TextValue
                            value={committee.ownership ?? ''}
                            label={t('ownership')}
                            placeholder={common('addValue')}
                            save={(ownership) => api.save({ ownership })}
                        />
                    </Property>
                    <Property label={t('description')} quiet={true} empty={!committee.description}>
                        <RecordTextField
                            value={committee.description ?? ''}
                            label={t('description')}
                            placeholder={t('descriptionPlaceholder')}
                            save={(description) => api.save({ description })}
                        />
                    </Property>
                </PropertySheet>
            </fieldset>
            <RecordSection
                ruled={true}
                title={t('tasks')}
                aside={
                    <>
                        {committee.stats.open > 0 && (
                            <span className="rounded-md bg-text/8 px-1.5 py-px text-[0.6875rem] font-medium tabular-nums">
                                {committee.stats.open}
                            </span>
                        )}
                        {committee.stats.open > 0 && (
                            <Link
                                href={`/tasks?view=all&committee=${committee.id}`}
                                className={cn(quietLink, 'ms-auto')}
                            >
                                {t('viewTasks', { count: committee.stats.open })}
                                <ChevronRight aria-hidden={true} className="size-3.5 rtl:rotate-180" />
                            </Link>
                        )}
                    </>
                }
            >
                <LinkedTasks
                    tasks={committee.tasks}
                    today={today}
                    add={open ? addTask : undefined}
                    addLabel={tasks('title')}
                    addPlaceholder={notes('addTask')}
                    emptyText={common('noMatches')}
                />
            </RecordSection>
            <RecordSection
                ruled={true}
                title={t('notes')}
                aside={
                    <>
                        {committee.note_count > 0 && (
                            <span className="rounded-md bg-text/8 px-1.5 py-px text-[0.6875rem] font-medium tabular-nums">
                                {committee.note_count}
                            </span>
                        )}
                        <span className="ms-auto flex items-center gap-1">
                            {open && (
                                <Link href={`/notes?committee=${committee.id}&new=1`} className={quietLink}>
                                    <Plus aria-hidden={true} className="size-3.5" />
                                    {notes('newNote')}
                                </Link>
                            )}
                            {committee.note_count > 0 && (
                                <Link href={`/notes?committee=${committee.id}`} className={quietLink}>
                                    {t('viewNotes', { count: committee.note_count })}
                                    <ChevronRight aria-hidden={true} className="size-3.5 rtl:rotate-180" />
                                </Link>
                            )}
                        </span>
                    </>
                }
            >
                {committee.notes.length === 0 ? (
                    <p className="px-2 text-sm text-text-muted">{common('noMatches')}</p>
                ) : (
                    <ul className="grid min-w-0 divide-y divide-text/[0.06] overflow-hidden rounded-2xl bg-text/[0.03] ring-1 ring-text/[0.08]">
                        {committee.notes.map((note) => (
                            <li key={note.id} className="min-w-0">
                                <Link
                                    href={`/notes?panel=${note.id}`}
                                    className="flex min-h-10 min-w-0 items-center gap-2.5 px-3 py-1.5 text-sm outline-none transition-colors hover:bg-text/[0.04] focus-visible:ring-3 focus-visible:ring-ring/50"
                                >
                                    <NotebookPen aria-hidden={true} className="size-3.5 shrink-0 text-text-muted/70" />
                                    <bdi className="min-w-0 flex-1 truncate text-[0.8125rem] font-medium">
                                        {note.title}
                                    </bdi>
                                    {note.note_type && (
                                        <span className="shrink-0 rounded-full bg-text/[0.06] px-2 py-0.5 text-[0.6875rem] text-text-muted">
                                            {notes(note.note_type)}
                                        </span>
                                    )}
                                    <time
                                        dateTime={note.note_date}
                                        className="shrink-0 text-xs text-text-muted/75 tabular-nums"
                                    >
                                        {date(note.note_date)}
                                    </time>
                                </Link>
                            </li>
                        ))}
                    </ul>
                )}
            </RecordSection>
            <details className="kpi-fold border-t border-border/60 pt-5">
                <summary className="flex min-h-8 cursor-pointer list-none items-center gap-1.5 px-2 text-xs font-semibold text-text-muted">
                    <ChevronRight className="size-3.5 shrink-0 rtl:rotate-180" aria-hidden={true} />
                    {t('activity')}
                    {committee.linked_activity.length > 0 && (
                        <span className="rounded-md bg-text/8 px-1.5 py-px text-[0.6875rem] font-medium tabular-nums">
                            {committee.linked_activity.length}
                        </span>
                    )}
                </summary>
                <div className="mt-2.5">
                    <LinkedActivityList entries={committee.linked_activity} />
                </div>
            </details>
        </div>
    );
}

const verbs: Record<string, string> = {
    created: 'actionCreate',
    archived: 'actionArchive',
    unarchived: 'actionUnarchive',
    deleted: 'actionDelete',
    restored: 'actionRestore',
    reordered: 'actionReorder',
};

const kinds = { committee: 'committee', task: 'taskEntity', note: 'noteEntity' } as const;

// COMM-B03: what was done to the committee and to the work it holds, newest first, on a frosted sheet.
function LinkedActivityList({ entries }: { entries: LinkedActivity[] }) {
    const t = useTranslations('committees');
    const format = useFormatter();

    if (entries.length === 0) {
        return <p className="px-2 text-sm text-text-muted">{t('noActivity')}</p>;
    }

    return (
        <ul className="divide-y divide-text/[0.06] overflow-hidden rounded-2xl bg-text/[0.03] ring-1 ring-text/[0.08]">
            {entries.map((entry) => (
                <li key={entry.id + entry.action} className="grid gap-0.5 px-3.5 py-2.5 text-[0.8125rem]">
                    <p>
                        {t('activityEntry', {
                            entity: t(kinds[entry.kind]),
                            action: t(verbs[entry.action.split('.').at(-1) ?? ''] ?? 'actionUpdate'),
                        })}
                    </p>
                    <time dateTime={entry.at} className="text-xs font-light text-text-muted">
                        {format.dateTime(new Date(entry.at), { dateStyle: 'medium', timeStyle: 'short' })}
                    </time>
                </li>
            ))}
        </ul>
    );
}
