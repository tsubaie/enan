import { Link } from '@inertiajs/react';
import { ChevronRight, NotebookPen, Plus, Globe, CircleDot, UserRound, Building2, FileText } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import { ChoiceSelect } from '@/components/ChoiceSelect';
import { Property, PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { RecordTextField } from '@/components/RecordTextField';
import { RecordTitleField, recordTitle } from '@/components/RecordTitleField';
import { TextValue } from '@/components/TextValue';
import { useReturnTo } from '@/entity/adapter/useReturnTo';
import type { RecordApi } from '@/entity/core/types';
import { DictateButton } from '@/layouts/voice-capture';
import { cn } from '@/lib/cn';
import { usePlainDate } from '@/lib/format';
import { LinkedTasks } from '@/pages/tasks/LinkedTasks';

import { CommitteeDecisions } from './CommitteeDecisions';
import { CommitteeMembers } from './CommitteeMembers';
import { scopes, statuses, type CommitteePatch, type CommitteeRecord } from './types';

type Props = {
    committee: CommitteeRecord;
    today: string;
    api: RecordApi<CommitteePatch>;
};

const quietLink =
    'inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-xs font-normal text-text-muted outline-none transition-colors hover:bg-text/8 hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50';

// COMM-B03: the committee's name and shared property sheet lead; tasks, notes and activity flow
// naturally underneath—no tabs—using the shared sheet pattern across every module.
export function CommitteeDetail({ committee, today, api }: Props) {
    const t = useTranslations('committees');
    const common = useTranslations('common');
    const returnTo = useReturnTo(committee.name);
    const errors = useTranslations('errors');
    const tasks = useTranslations('tasks');
    const notes = useTranslations('notes');
    const date = usePlainDate();
    const deleted = committee.deleted_at !== null;
    const readOnly = deleted || committee.can_edit === false;
    // COMM-B03: a committee that is archived or in the trash takes no new work.
    const open = !deleted && committee.status === 'active';
    const members = committee.members ?? [];
    const chair = members.find((member) => member.role === 'chair') ?? null;
    const secretary = members.find((member) => member.role === 'secretary') ?? null;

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
                {open && (
                    <div className="mt-2 px-2 empty:hidden">
                        <DictateButton
                            target={{ type: 'committee', id: committee.id, label: committee.name }}
                            defaultMode="meeting"
                            variant="outline"
                        />
                    </div>
                )}
            </div>
            <fieldset disabled={readOnly} data-autosave={true} className="grid min-w-0">
                <PropertySheet>
                    <Property icon={Globe} label={t('scope')} quiet={true}>
                        <ChoiceSelect
                            label={t('scope')}
                            value={committee.scope}
                            items={scopes.map((value) => ({ value, text: t(value), label: t(value) }))}
                            onChange={(scope) => api.save({ scope })}
                        />
                    </Property>
                    <Property icon={CircleDot} label={t('status')} quiet={true}>
                        <ChoiceSelect
                            label={t('status')}
                            value={committee.status}
                            items={statuses.map((value) => ({ value, text: t(value), label: t(value) }))}
                            onChange={(status) => api.save({ status })}
                        />
                    </Property>
                    {(chair || secretary) && (
                        <Property icon={UserRound} label={t('leadership')} quiet={true}>
                            <div className="flex flex-wrap items-center gap-x-3 gap-y-1 px-2 py-1 text-sm">
                                {chair && (
                                    <span className="inline-flex items-center gap-1.5">
                                        <span className="text-xs text-text-muted">{t('roleChair')}:</span>
                                        <Avatar name={chair.name} size="xs" />
                                        <bdi className="font-medium">{chair.name}</bdi>
                                    </span>
                                )}
                                {secretary && (
                                    <span className="inline-flex items-center gap-1.5">
                                        <span className="text-xs text-text-muted">{t('roleSecretary')}:</span>
                                        <Avatar name={secretary.name} size="xs" />
                                        <bdi className="font-medium">{secretary.name}</bdi>
                                    </span>
                                )}
                            </div>
                        </Property>
                    )}
                    <Property icon={Building2} label={t('ownership')} quiet={true} empty={!committee.ownership}>
                        <TextValue
                            value={committee.ownership ?? ''}
                            label={t('ownership')}
                            placeholder={common('addValue')}
                            save={(ownership) => api.save({ ownership })}
                        />
                    </Property>
                    <Property icon={FileText} label={t('description')} quiet={true} empty={!committee.description}>
                        <RecordTextField
                            value={committee.description ?? ''}
                            label={t('description')}
                            placeholder={t('descriptionPlaceholder')}
                            save={(description) => api.save({ description })}
                        />
                    </Property>
                </PropertySheet>
            </fieldset>
            <CommitteeDecisions committee={committee} today={today} readOnly={readOnly} canAddTask={open} />
            <CommitteeMembers committee={committee} readOnly={readOnly} />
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
                        <span className="ms-auto flex flex-wrap justify-end gap-1">
                            {committee.stats.open > 0 && (
                                <Link
                                    href={returnTo(`/tasks?view=all&committee=${committee.id}`)}
                                    className={quietLink}
                                >
                                    {t('viewTasks', { count: committee.stats.open })}
                                    <ChevronRight aria-hidden={true} className="size-3.5 rtl:rotate-180" />
                                </Link>
                            )}
                            {/* COMM-B03: completed work is a click away, in the Tasks list's Completed view. */}
                            {committee.stats.completed > 0 && (
                                <Link
                                    href={returnTo(`/tasks?view=completed&committee=${committee.id}`)}
                                    className={quietLink}
                                >
                                    {tasks('viewCompleted', { count: committee.stats.completed })}
                                    <ChevronRight aria-hidden={true} className="size-3.5 rtl:rotate-180" />
                                </Link>
                            )}
                        </span>
                    </>
                }
            >
                <LinkedTasks
                    tasks={committee.tasks}
                    from={committee.name}
                    today={today}
                    add={open ? { action: `/committees/${committee.id}/tasks`, list: 'committees' } : undefined}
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
                                <Link href={returnTo(`/notes?committee=${committee.id}`)} className={quietLink}>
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
                                    href={returnTo(`/notes?panel=${note.id}`)}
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
        </div>
    );
}
