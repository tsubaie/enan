import { Link } from '@inertiajs/react';
import { ChevronRight, CornerDownRight } from 'lucide-react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Avatar, HUES, hueOf, initials, tintOf } from '@/components/Avatar';
import { Checkbox } from '@/components/Checkbox';
import { Input } from '@/components/Input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/Popover';
import { Property, PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { RecordTextField } from '@/components/RecordTextField';
import { RecordTitleField, recordField, recordTitle } from '@/components/RecordTitleField';
import { Segmented } from '@/components/Segmented';
import { TagField } from '@/components/TagField';
import { useComments } from '@/entity/adapter/useComments';
import { EntityComments } from '@/entity/core/EntityComments';
import type { RecordApi } from '@/entity/core/types';
import { cn } from '@/lib/cn';
import { useNoteDate } from '@/pages/notes/date-label';
import { useDueLabel } from '@/pages/tasks/due-label';

import { kinds, type PersonPatch, type PersonRecord } from './types';

type Props = {
    person: PersonRecord;
    today: string;
    /** PEOPLE-B10: the tags already in use on people. */
    tags: string[];
    api: RecordApi<PersonPatch>;
    /** The signed-in member's name. */
    me?: string | undefined;
};

// Two strips of four: who they are to the workspace, then how they are addressed and reached.
const standing = ['organization', 'role_title'] as const;
const contact = ['display_name', 'honorific', 'email', 'phone'] as const;

const labels = {
    display_name: 'displayName',
    honorific: 'honorific',
    organization: 'organization',
    role_title: 'roleTitle',
    email: 'email',
    phone: 'phone',
} as const;

// Ported from Enan's PersonDetail: the person's mark beside their name, which is the editable
// heading (PEOPLE-B12); then the properties as one strip of facts, each saving on its own; their
// notes; the tasks they hold; and the comments.
export function PersonDetail({ person, today, tags, api, me }: Props) {
    const t = useTranslations('people');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    const comments = useComments('person', person.id, 'people');
    const deleted = person.deleted_at !== null;

    return (
        <div className="grid min-w-0 gap-7">
            <div className="record-hero flex min-w-0 items-start gap-3">
                <div className="flex h-9 shrink-0 items-center ps-2">
                    {deleted ? (
                        <Avatar name={person.full_name} hue={person.color_hue} letters={person.initials} />
                    ) : (
                        <MarkEditor person={person} save={api.save} />
                    )}
                </div>
                <div className="min-w-0 flex-1">
                    {deleted ? (
                        <h2 tabIndex={-1} dir="auto" className={cn(recordTitle, 'plaintext px-2 outline-none')}>
                            {person.full_name}
                        </h2>
                    ) : (
                        <RecordTitleField
                            value={person.full_name}
                            label={t('fullName')}
                            required={common('nameRequired')}
                            save={(full_name) => api.save({ full_name })}
                        />
                    )}
                </div>
            </div>
            <fieldset disabled={deleted} data-autosave={true} className="grid min-w-0 gap-7">
                {/* The same strip of facts a task's record leads with, so the two records read as one family. */}
                <PropertySheet layout="strip">
                    {standing.map((field) => (
                        <Property key={field} label={t(labels[field])} quiet={true} empty={!person[field]}>
                            <TextValue
                                value={person[field] ?? ''}
                                label={t(labels[field])}
                                type="text"
                                placeholder={common('addValue')}
                                error={api.errors[field] ? errors('validation_failed') : undefined}
                                save={(value) => api.save({ [field]: value })}
                            />
                        </Property>
                    ))}
                    <Property label={t('kind')}>
                        {/* PEOPLE-B11: both values in view, and the other one saves on the press. */}
                        <Segmented
                            label={t('kind')}
                            value={person.kind}
                            options={kinds.map((value) => ({ value, label: common(value) }))}
                            // Someone made internal becomes assignable with the same save; the box beside it takes that back.
                            onChange={(kind) =>
                                api.save(kind === 'internal' ? { kind, is_assignable: true } : { kind })
                            }
                        />
                    </Property>
                    <Property label={t('assignment')}>
                        <span className="flex min-h-9 items-center gap-2 px-2.5 text-sm">
                            <Checkbox
                                aria-label={t('isAssignable')}
                                checked={person.is_assignable}
                                onCheckedChange={(is_assignable) => api.save({ is_assignable })}
                            />
                            {t('assignableValue')}
                        </span>
                    </Property>
                </PropertySheet>
                <PropertySheet layout="strip">
                    {contact.map((field) => (
                        <Property key={field} label={t(labels[field])} quiet={true} empty={!person[field]}>
                            <TextValue
                                value={person[field] ?? ''}
                                label={t(labels[field])}
                                type={field === 'email' ? 'email' : field === 'phone' ? 'tel' : 'text'}
                                placeholder={common('addValue')}
                                error={api.errors[field] ? errors('validation_failed') : undefined}
                                save={(value) => api.save({ [field]: value })}
                            />
                        </Property>
                    ))}
                </PropertySheet>
                {/* Outside the sheet, which clips at its rounded edge: the list of tags opens under the input. */}
                <RecordSection title={t('tags')}>
                    <div className="px-2">
                        <TagField tags={person.tags} suggestions={tags} save={(next) => api.save({ tags: next })} />
                    </div>
                </RecordSection>
                <RecordSection title={t('notes')} ruled={true}>
                    <RecordTextField
                        value={person.notes ?? ''}
                        label={t('notes')}
                        placeholder={t('notesPlaceholder')}
                        save={(notes) => api.save({ notes })}
                    />
                </RecordSection>
            </fieldset>
            {person.tasks.length > 0 && <AssignedTasks person={person} today={today} />}
            {person.recent_notes.length > 0 && <MentioningNotes person={person} today={today} />}
            <EntityComments
                comments={person.comments}
                canComment={person.can_comment}
                maxPinned={person.max_pinned_comments}
                me={me}
                {...comments}
            />
        </div>
    );
}

// PEOPLE-B15: the mark is the way to its own letters and colour: a field for the letters, which shows
// the name's own while nobody has typed any, then the twelve hues with the one in use ringed.
function MarkEditor({ person, save }: { person: PersonRecord; save: (patch: PersonPatch) => void }) {
    const t = useTranslations('people');
    const current = person.color_hue ?? hueOf(person.full_name);

    return (
        <Popover>
            <PopoverTrigger
                aria-label={t('changeMark')}
                title={t('changeMark')}
                className="rounded-full outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
            >
                <Avatar name={person.full_name} hue={person.color_hue} letters={person.initials} />
            </PopoverTrigger>
            <PopoverContent className="grid w-auto gap-3">
                <TextValue
                    value={person.initials ?? ''}
                    label={t('initials')}
                    type="text"
                    maxLength={2}
                    placeholder={initials(person.full_name)}
                    error={undefined}
                    save={(letters) => save({ initials: letters })}
                />
                <div role="radiogroup" aria-label={t('changeColor')} className="grid grid-cols-6 gap-2">
                    {HUES.map((hue) => (
                        <button
                            key={hue}
                            type="button"
                            role="radio"
                            aria-checked={hue === current}
                            aria-label={t('colorNumber', { number: hue / 30 + 1 })}
                            className="size-7 rounded-full outline-none hover:scale-110 focus-visible:ring-3 focus-visible:ring-ring/50 aria-checked:ring-2 aria-checked:ring-text aria-checked:ring-offset-2 aria-checked:ring-offset-popover"
                            style={{ background: tintOf(hue) }}
                            onClick={() => save({ color_hue: hue })}
                        />
                    ))}
                </div>
            </PopoverContent>
        </Popover>
    );
}

type TextValueProps = {
    value: string;
    label: string;
    type: 'text' | 'email' | 'tel';
    placeholder: string;
    maxLength?: number;
    error: string | undefined;
    save: (value: string | null) => void;
};

// One line of text edited where it is read: it saves a changed value on leave, and on Enter, which
// keeps the caret where it is so Esc still closes what the field sits in (a popup) and not the record.
function TextValue({ value, label, type, placeholder, maxLength = 500, error, save }: TextValueProps) {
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
        <span className="grid min-w-0 gap-0.5">
            <Input
                // The browser sets a phone field left to right even when empty, which turns its placeholder round.
                type={type === 'tel' ? 'text' : type}
                inputMode={type === 'tel' ? 'tel' : undefined}
                // An address or a number reads left to right in either language; the empty field keeps the page's.
                dir={type === 'text' || !draft ? undefined : 'ltr'}
                value={draft}
                maxLength={maxLength}
                aria-label={label}
                aria-invalid={error ? true : undefined}
                placeholder={placeholder}
                className={cn(recordField, 'px-2 rtl:text-right')}
                onChange={(event) => setDraft(event.target.value)}
                onKeyDown={(event) => event.key === 'Enter' && commit()}
                onBlur={commit}
            />
            {error && (
                <span role="alert" className="px-2 text-xs text-danger">
                    {error}
                </span>
            )}
        </span>
    );
}

// PEOPLE-B03: the open tasks this person holds, the most pressing first, each opening its own record.
function AssignedTasks({ person, today }: { person: PersonRecord; today: string }) {
    const t = useTranslations('tasks');
    const due = useDueLabel(today);

    return (
        <RecordSection title={t('assignedTasks')} ruled={true}>
            {/* The lines a task's own checklist uses, so tasks read the same wherever they are listed. */}
            <ul className="record-lines grid min-w-0">
                {person.tasks.map((task) => {
                    const label = due(task);

                    return (
                        <li key={task.id} className="rounded-lg">
                            <Link
                                // A subtask has no record of its own: it opens the task it belongs to.
                                href={`/tasks?view=all&panel=${task.parent?.id ?? task.id}`}
                                className="group flex min-h-8 min-w-0 items-center rounded-lg pe-2 text-sm outline-none focus-visible:ring-3 focus-visible:ring-ring/50 pointer-coarse:min-h-11"
                            >
                                <span aria-hidden={true} className="flex w-11 shrink-0 justify-center">
                                    <span className="size-4 rounded-full border border-text-muted" />
                                </span>
                                <span className="grid min-w-0 flex-1 px-2 py-1">
                                    <bdi className="truncate">{task.title}</bdi>
                                    {/* A subtask says so, and names the task it is part of. */}
                                    {task.parent && (
                                        <span className="flex min-w-0 items-center gap-1 text-xs font-light text-text-muted/70">
                                            <CornerDownRight
                                                aria-hidden={true}
                                                className="size-3 shrink-0 rtl:-scale-x-100"
                                            />
                                            <span className="shrink-0">{t('subtaskOf')}</span>
                                            <bdi className="truncate">{task.parent.title}</bdi>
                                        </span>
                                    )}
                                </span>
                                {label && task.due_date && (
                                    <time
                                        dateTime={task.due_date}
                                        title={label.absolute}
                                        className={cn(
                                            'shrink-0 px-2 text-xs text-text-muted tabular-nums',
                                            label.tone === 'danger' && 'font-medium text-danger',
                                            label.tone === 'accent' && 'font-medium text-accent',
                                        )}
                                    >
                                        {label.tone === 'danger' ? `${t('overdue')} · ${label.label}` : label.label}
                                    </time>
                                )}
                                {/* Says the line goes somewhere: it opens the task. */}
                                <ChevronRight
                                    aria-hidden={true}
                                    className="size-4 shrink-0 text-text-muted/60 transition-colors group-hover:text-text group-focus-visible:text-text rtl:rotate-180"
                                />
                            </Link>
                        </li>
                    );
                })}
            </ul>
            <Link
                href={`/tasks?view=all&owner=${person.id}`}
                className="ms-11 inline-flex items-center gap-1 justify-self-start rounded-full px-2 py-1 text-xs text-text-muted outline-none hover:bg-text/8 hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50"
            >
                {t('viewAssigned', { count: person.open_tasks })}
                <ChevronRight aria-hidden={true} className="size-3.5 rtl:rotate-180" />
            </Link>
        </RecordSection>
    );
}

// NOTES-B15: the latest notes that mention the person, and the way to all of them.
function MentioningNotes({ person, today }: { person: PersonRecord; today: string }) {
    const t = useTranslations('notes');
    const date = useNoteDate(today);

    return (
        <RecordSection title={t('personNotes')} ruled={true}>
            <ul className="record-lines grid min-w-0">
                {person.recent_notes.map((note) => (
                    <li key={note.id} className="rounded-lg">
                        <Link
                            href={`/notes?panel=${note.id}`}
                            className="group flex min-h-8 min-w-0 items-center rounded-lg px-2 text-sm outline-none focus-visible:ring-3 focus-visible:ring-ring/50 pointer-coarse:min-h-11"
                        >
                            <bdi className="min-w-0 flex-1 truncate py-1">{note.title}</bdi>
                            <time
                                dateTime={note.note_date}
                                className="shrink-0 px-2 text-xs text-text-muted tabular-nums"
                            >
                                {date(note.note_date)}
                            </time>
                            <ChevronRight
                                aria-hidden={true}
                                className="size-4 shrink-0 text-text-muted/60 transition-colors group-hover:text-text group-focus-visible:text-text rtl:rotate-180"
                            />
                        </Link>
                    </li>
                ))}
            </ul>
            <Link
                href={`/notes?person=${person.id}`}
                className="inline-flex items-center gap-1 justify-self-start rounded-full px-2 py-1 text-xs text-text-muted outline-none hover:bg-text/8 hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50"
            >
                {t('viewNotes', { count: person.note_count })}
                <ChevronRight aria-hidden={true} className="size-3.5 rtl:rotate-180" />
            </Link>
        </RecordSection>
    );
}
