import { Link } from '@inertiajs/react';
import { ChevronRight, Plus } from 'lucide-react';
import { Fragment, useState, type ReactNode } from 'react';
import { useFormatter, useTranslations } from 'use-intl';

import { ChoiceSelect } from '@/components/ChoiceSelect';
import { Input } from '@/components/Input';
import { Property, PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { RecordTextField } from '@/components/RecordTextField';
import { RecordTitleField, recordField, recordTitle } from '@/components/RecordTitleField';
import { Segmented } from '@/components/Segmented';
import type { RecordApi } from '@/entity/core/types';
import { cn } from '@/lib/cn';
import { NoteRow } from '@/pages/notes/NoteRow';
import { TaskRow } from '@/pages/tasks/TaskRow';

import { scopes, statuses, type CommitteePatch, type CommitteeRecord, type LinkedActivity } from './types';

type Props = {
    committee: CommitteeRecord;
    today: string;
    api: RecordApi<CommitteePatch>;
};

type Tab = 'tasks' | 'notes' | 'activity';

const tabs: Tab[] = ['tasks', 'notes', 'activity'];

// Ported from Enan's CommitteeDetail (COMM-B03): the name is the editable heading; scope, status and
// ownership are its properties; then the description; then the linked work, switched with a capsule
// segmented control: the committee's tasks, its notes, and what was done to any of them.
export function CommitteeDetail({ committee, today, api }: Props) {
    const t = useTranslations('committees');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    const tasks = useTranslations('tasks');
    const notes = useTranslations('notes');
    const [tab, setTab] = useState<Tab>('tasks');
    const deleted = committee.deleted_at !== null;
    // COMM-B03: a committee that is archived or in the trash takes no new work.
    const open = !deleted && committee.status === 'active';

    return (
        <div className="grid min-w-0 gap-7">
            <div className="record-hero min-w-0">
                {deleted ? (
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
            <fieldset disabled={deleted} data-autosave={true} className="grid min-w-0 gap-7">
                <PropertySheet layout="strip">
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
                        <Ownership
                            value={committee.ownership ?? ''}
                            label={t('ownership')}
                            placeholder={common('addValue')}
                            save={(ownership) => api.save({ ownership })}
                        />
                    </Property>
                </PropertySheet>
                <RecordSection title={t('description')} ruled={true}>
                    <RecordTextField
                        value={committee.description ?? ''}
                        label={t('description')}
                        placeholder={t('descriptionPlaceholder')}
                        save={(description) => api.save({ description })}
                    />
                </RecordSection>
            </fieldset>
            <section aria-label={t('linkedWork')} className="grid min-w-0 gap-4 border-t border-border/60 pt-6">
                <Segmented
                    label={t('linkedWork')}
                    value={tab}
                    options={tabs.map((value) => ({ value, label: t(value) }))}
                    onChange={setTab}
                />
                {tab === 'tasks' && (
                    <Linked
                        empty={committee.tasks.length === 0}
                        create={open ? `/tasks?view=all&committee=${committee.id}&new=1` : null}
                        createLabel={tasks('newTask')}
                        all={`/tasks?view=all&committee=${committee.id}`}
                        allLabel={t('viewTasks', { count: committee.stats.open })}
                    >
                        {committee.tasks.map((task, index) => (
                            <Fragment key={task.id}>
                                {/* The due-date bands of the tasks list, so tasks read the same wherever they are listed. */}
                                {task.band && task.band !== committee.tasks[index - 1]?.band && (
                                    <li className="px-2 pt-2 text-xs font-medium text-text-muted">
                                        {tasks(task.band)}
                                    </li>
                                )}
                                <LinkedRow href={`/tasks?view=all&panel=${task.id}`}>
                                    {/* The reader is already in the committee, so its name is left out. */}
                                    <TaskRow task={{ ...task, committee: null }} today={today} />
                                </LinkedRow>
                            </Fragment>
                        ))}
                    </Linked>
                )}
                {tab === 'notes' && (
                    <Linked
                        empty={committee.notes.length === 0}
                        create={open ? `/notes?committee=${committee.id}&new=1` : null}
                        createLabel={notes('newNote')}
                        all={`/notes?committee=${committee.id}`}
                        allLabel={t('viewNotes', { count: committee.note_count })}
                    >
                        {committee.notes.map((note) => (
                            <LinkedRow key={note.id} href={`/notes?panel=${note.id}`}>
                                <NoteRow note={{ ...note, committee: null }} today={today} />
                            </LinkedRow>
                        ))}
                    </Linked>
                )}
                {tab === 'activity' && <LinkedActivityList entries={committee.linked_activity} />}
            </section>
        </div>
    );
}

type OwnershipProps = { value: string; label: string; placeholder: string; save: (value: string | null) => void };

// One line of text edited where it is read: it saves a changed value on leave and on Enter.
function Ownership({ value, label, placeholder, save }: OwnershipProps) {
    const [draft, setDraft] = useState(value);
    const [seen, setSeen] = useState(value);

    if (seen !== value) {
        setSeen(value);
        setDraft(value);
    }

    const commit = () => {
        const next = draft.trim();

        if (next !== value) {
            save(next || null);
        }
    };

    return (
        <Input
            value={draft}
            maxLength={500}
            aria-label={label}
            placeholder={placeholder}
            className={cn(recordField, 'px-2')}
            onChange={(event) => setDraft(event.target.value)}
            onKeyDown={(event) => event.key === 'Enter' && commit()}
            onBlur={commit}
        />
    );
}

type LinkedProps = {
    empty: boolean;
    /** Where a new record of this kind, already in the committee, is started; null when it takes none. */
    create: string | null;
    createLabel: string;
    all: string;
    allLabel: string;
    children: ReactNode;
};

const quietLink =
    'inline-flex items-center gap-1 rounded-full px-2 py-1 text-xs text-text-muted outline-none hover:bg-text/8 hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50';

// One tab of linked work: the way to add to it, its first rows, and the way to all of it.
function Linked({ empty, create, createLabel, all, allLabel, children }: LinkedProps) {
    const common = useTranslations('common');

    return (
        <div className="grid min-w-0 gap-2">
            {create && (
                <Link href={create} className={cn(quietLink, 'justify-self-start')}>
                    <Plus aria-hidden={true} className="size-3.5" />
                    {createLabel}
                </Link>
            )}
            {empty ? (
                <p className="px-2 py-2 text-sm text-text-muted">{common('noMatches')}</p>
            ) : (
                <>
                    <ul className="grid min-w-0 gap-2">{children}</ul>
                    <Link href={all} className={cn(quietLink, 'justify-self-start')}>
                        {allLabel}
                        <ChevronRight aria-hidden={true} className="size-3.5 rtl:rotate-180" />
                    </Link>
                </>
            )}
        </div>
    );
}

// A linked record as its own module's card, which opens it there.
function LinkedRow({ href, children }: { href: string; children: ReactNode }) {
    return (
        <li className="min-w-0">
            <Link
                href={href}
                className="flex min-w-0 items-center gap-3 rounded-xl border px-3 py-2.5 outline-none hover:bg-text/5 focus-visible:ring-3 focus-visible:ring-ring/50"
            >
                {children}
            </Link>
        </li>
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

// COMM-B03: what was done to the committee and to the work it holds, newest first, on an inset sheet.
function LinkedActivityList({ entries }: { entries: LinkedActivity[] }) {
    const t = useTranslations('committees');
    const format = useFormatter();

    if (entries.length === 0) {
        return <p className="px-2 text-sm text-text-muted">{t('noActivity')}</p>;
    }

    return (
        <ul className="divide-y divide-border/70 overflow-hidden rounded-xl border bg-bg/50">
            {entries.map((entry) => (
                <li key={entry.id + entry.action} className="grid gap-0.5 px-3 py-2.5 text-sm">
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
