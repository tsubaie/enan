import { Form, Link, usePage } from '@inertiajs/react';
import {
    ChevronRight,
    CornerDownRight,
    UserPlus,
    Contact,
    ListChecks,
    Building2,
    BriefcaseBusiness,
    UserRound,
    Mail,
    Phone,
    Badge,
    Tags,
    FileText,
} from 'lucide-react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { checklist, duePill } from '@/pages/tasks/checklist';
import { Avatar, HUES, hueOf, initials, tintOf } from '@/components/Avatar';
import { useReturnTo } from '@/entity/adapter/useReturnTo';
import { Button } from '@/components/Button';
import { Checkbox } from '@/components/Checkbox';
import { ChoiceSelect } from '@/components/ChoiceSelect';
import { Dialog, DialogContent, DialogTitle } from '@/components/Dialog';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/Popover';
import { Property, PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { RecordTextField } from '@/components/RecordTextField';
import { RecordTitleField, recordTitle } from '@/components/RecordTitleField';
import { Segmented } from '@/components/Segmented';
import { TagField } from '@/components/TagField';
import { TextValue } from '@/components/TextValue';
import { useComments } from '@/entity/adapter/useComments';
import { EntityComments } from '@/entity/core/EntityComments';
import type { RecordApi } from '@/entity/core/types';
import type { Mentionable } from '@/components/markdown/mentions';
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
    /** EP-B54: everyone a comment can mention. */
    mentionable?: Mentionable[] | undefined;
};

// Identity fields precede the assignment controls, followed by contact details.
const standing = ['organization', 'role_title'] as const;
const contact = ['display_name', 'honorific', 'email', 'phone'] as const;

const icons = {
    organization: Building2,
    role_title: BriefcaseBusiness,
    display_name: UserRound,
    honorific: Badge,
    email: Mail,
    phone: Phone,
};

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
export function PersonDetail({ person, today, tags, api, me, mentionable }: Props) {
    const t = useTranslations('people');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    const comments = useComments('person', person.id, 'people');
    const deleted = person.deleted_at !== null;
    const readOnly = deleted || person.can_edit === false;

    return (
        <div className="grid min-w-0 gap-7">
            <div className="record-hero flex min-w-0 items-start gap-3">
                <div className="flex h-9 shrink-0 items-center ps-2">
                    {readOnly ? (
                        <Avatar name={person.full_name} hue={person.color_hue} letters={person.initials} />
                    ) : (
                        <MarkEditor person={person} save={api.save} />
                    )}
                </div>
                <div className="min-w-0 flex-1">
                    {readOnly ? (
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
            <fieldset disabled={readOnly} data-autosave={true} className="grid min-w-0 gap-7">
                <PropertySheet>
                    {standing.map((field) => (
                        <Property
                            icon={icons[field]}
                            key={field}
                            label={t(labels[field])}
                            quiet={true}
                            empty={!person[field]}
                        >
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
                    <Property icon={Contact} label={t('kind')}>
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
                    <Property icon={ListChecks} label={t('assignment')}>
                        <span className="flex min-h-9 items-center gap-2 px-2.5 text-sm">
                            <Checkbox
                                aria-label={t('isAssignable')}
                                checked={person.is_assignable}
                                onCheckedChange={(is_assignable) => api.save({ is_assignable })}
                            />
                            {t('assignableValue')}
                        </span>
                    </Property>

                    {contact.map((field) => (
                        <Property
                            icon={icons[field]}
                            key={field}
                            label={t(labels[field])}
                            quiet={true}
                            empty={!person[field]}
                        >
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
                    <Property icon={Tags} label={t('tags')} quiet empty={!person.tags.length}>
                        <div className="px-2">
                            <TagField tags={person.tags} suggestions={tags} save={(next) => api.save({ tags: next })} />
                        </div>
                    </Property>
                    <Property icon={FileText} label={t('notes')} quiet empty={!person.notes}>
                        <RecordTextField
                            value={person.notes ?? ''}
                            label={t('notes')}
                            placeholder={t('notesPlaceholder')}
                            save={(notes) => api.save({ notes })}
                        />
                    </Property>
                </PropertySheet>
            </fieldset>
            {(person.account !== null || person.can_grant_access) && <WorkspaceAccess person={person} />}
            {(person.tasks.length > 0 || person.completed_tasks > 0) && <AssignedTasks person={person} today={today} />}
            {person.recent_notes.length > 0 && <MentioningNotes person={person} today={today} />}
            <EntityComments
                comments={person.comments}
                canComment={person.can_comment}
                maxPinned={person.max_pinned_comments}
                me={me}
                people={mentionable}
                {...comments}
            />
        </div>
    );
}

function WorkspaceAccess({ person }: { person: PersonRecord }) {
    const t = useTranslations('people');
    const c = useTranslations('common');
    const [open, setOpen] = useState(false);

    return (
        <RecordSection title={t('workspaceAccess')} ruled={true}>
            {person.account ? (
                <div className="flex flex-wrap items-center justify-between gap-2 px-2 text-sm">
                    <div className="flex flex-wrap items-center gap-2">
                        <span
                            className={cn(
                                'inline-flex h-6 items-center rounded-full px-2.5 text-xs font-medium',
                                person.account.is_active
                                    ? 'bg-success/12 text-success'
                                    : 'bg-text/[0.06] text-text-muted',
                            )}
                        >
                            {person.account.is_active ? c('active') : c('inactive')}
                        </span>
                        <span className="text-xs text-text-muted">
                            {person.account.role === 'admin' ? t('roleAdmin') : t('roleMember')}
                        </span>
                        <span className="text-xs text-text-muted" dir="ltr">
                            {person.account.email}
                        </span>
                    </div>
                    <Link
                        href="/admin/users"
                        className="text-xs font-medium text-accent underline-offset-4 hover:underline"
                    >
                        {t('manageInAdmin')}
                    </Link>
                </div>
            ) : (
                <div className="flex flex-wrap items-center justify-between gap-2 px-2 text-sm">
                    <span className="text-text-muted">{t('noAccountYet')}</span>
                    <Button
                        size="sm"
                        variant="outline"
                        className="h-8 gap-1.5 rounded-full px-3 text-xs"
                        onClick={() => setOpen(true)}
                    >
                        <UserPlus className="size-3.5" aria-hidden={true} />
                        {t('grantAccess')}
                    </Button>
                </div>
            )}
            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent closeLabel={c('close')}>
                    <DialogTitle>{t('grantAccessTitle', { name: person.full_name })}</DialogTitle>
                    {open && <GrantAccessForm key={person.id} person={person} />}
                </DialogContent>
            </Dialog>
        </RecordSection>
    );
}

function GrantAccessForm({ person }: { person: PersonRecord }) {
    const t = useTranslations('people');
    const c = useTranslations('common');
    const errors = useTranslations('errors');
    const [role, setRole] = useState<'admin' | 'member'>('member');
    const [accessScope, setAccessScope] = useState<'own' | 'all'>('own');
    const [done, setDone] = useState(false);
    const flash = usePage().flash as { temporary_password?: unknown };
    const password = typeof flash.temporary_password === 'string' ? flash.temporary_password : null;

    if (done && password) {
        return (
            <div className="grid gap-3">
                <p>{t('temporaryPassword')}</p>
                <code className="rounded-lg bg-surface-raised p-4 break-all" dir="ltr">
                    {password}
                </code>
            </div>
        );
    }

    const roles: { value: 'admin' | 'member'; label: string; text: string }[] = [
        { value: 'member', label: t('roleMember'), text: t('roleMember') },
        { value: 'admin', label: t('roleAdmin'), text: t('roleAdmin') },
    ];
    const scopes: { value: 'own' | 'all'; label: string; text: string }[] = [
        { value: 'own', label: t('scopeOwn'), text: t('scopeOwn') },
        { value: 'all', label: t('scopeAll'), text: t('scopeAll') },
    ];

    return (
        <Form
            action={`/people/${person.id}/user`}
            method="post"
            className="grid gap-4"
            options={{ preserveScroll: true, preserveState: true }}
            onSuccess={() => setDone(true)}
        >
            {({ errors: failed, processing }) => (
                <>
                    <p className="text-sm text-text-muted">{t('grantAccessDescription')}</p>
                    {failed.person_id && <p className="text-sm text-danger">{errors('rule_violation')}</p>}
                    <Field
                        label={t('email')}
                        error={
                            failed.email &&
                            (failed.email === 'email_taken' ? errors('email_taken') : errors('validation_failed'))
                        }
                    >
                        {(control) => (
                            <Input name="email" type="email" defaultValue={person.email ?? ''} required {...control} />
                        )}
                    </Field>
                    <Field label={t('accountRole')}>
                        {(control) => (
                            <ChoiceSelect
                                id={control.id}
                                name="role"
                                label={t('accountRole')}
                                items={roles}
                                value={role}
                                onChange={setRole}
                            />
                        )}
                    </Field>
                    {role === 'member' && (
                        <Field label={t('accessScope')}>
                            {(control) => (
                                <ChoiceSelect
                                    id={control.id}
                                    name="access_scope"
                                    label={t('accessScope')}
                                    items={scopes}
                                    value={accessScope}
                                    onChange={setAccessScope}
                                />
                            )}
                        </Field>
                    )}
                    <Button disabled={processing} type="submit">
                        {processing ? c('saving') : t('grantAccess')}
                    </Button>
                </>
            )}
        </Form>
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

const moreLink =
    'inline-flex items-center gap-1 rounded-full px-2 py-1 text-xs text-text-muted outline-none hover:bg-text/8 hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50';

// PEOPLE-B03: the open tasks this person holds, the most pressing first, each opening its own record.
function AssignedTasks({ person, today }: { person: PersonRecord; today: string }) {
    const returnTo = useReturnTo(person.full_name);
    const t = useTranslations('tasks');
    const due = useDueLabel(today);

    return (
        <RecordSection title={t('assignedTasks')} ruled={true}>
            {person.tasks.length > 0 && (
                <div className={checklist.surface}>
                    <ul className={checklist.lines}>
                        {person.tasks.map((task) => {
                            const label = due(task);

                            return (
                                <li key={task.id}>
                                    <Link
                                        // A subtask has no record of its own: it opens the task it belongs to.
                                        href={returnTo(`/tasks?view=all&panel=${task.parent?.id ?? task.id}`)}
                                        className={cn(
                                            checklist.row,
                                            'group rounded-lg outline-none focus-visible:ring-3 focus-visible:ring-inset focus-visible:ring-ring/50',
                                        )}
                                    >
                                        <span aria-hidden={true} className="flex w-11 shrink-0 justify-center">
                                            <span className="size-4 rounded-full border border-text-muted" />
                                        </span>
                                        <span className="grid min-w-0 flex-1 px-2 py-1">
                                            <bdi className="truncate font-normal">{task.title}</bdi>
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
                                                className={cn(checklist.due, duePill[label.tone])}
                                            >
                                                {label.tone === 'danger'
                                                    ? `${t('overdue')} · ${label.label}`
                                                    : label.label}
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
                </div>
            )}
            <span className="ms-11 flex flex-wrap gap-1">
                {person.open_tasks > 0 && (
                    <Link href={returnTo(`/tasks?view=all&owner=${person.id}`)} className={moreLink}>
                        {t('viewAssigned', { count: person.open_tasks })}
                        <ChevronRight aria-hidden={true} className="size-3.5 rtl:rotate-180" />
                    </Link>
                )}
                {/* PEOPLE-B03: their completed work, in the Tasks list's Completed view. */}
                {person.completed_tasks > 0 && (
                    <Link href={returnTo(`/tasks?view=completed&owner=${person.id}`)} className={moreLink}>
                        {t('viewCompleted', { count: person.completed_tasks })}
                        <ChevronRight aria-hidden={true} className="size-3.5 rtl:rotate-180" />
                    </Link>
                )}
            </span>
        </RecordSection>
    );
}

// NOTES-B15: the latest notes that mention the person, and the way to all of them.
function MentioningNotes({ person, today }: { person: PersonRecord; today: string }) {
    const returnTo = useReturnTo(person.full_name);
    const t = useTranslations('notes');
    const date = useNoteDate(today);

    return (
        <RecordSection title={t('personNotes')} ruled={true}>
            <ul className="record-lines grid min-w-0">
                {person.recent_notes.map((note) => (
                    <li key={note.id} className="rounded-lg">
                        <Link
                            href={returnTo(`/notes?panel=${note.id}`)}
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
                href={returnTo(`/notes?person=${person.id}`)}
                className="inline-flex items-center gap-1 justify-self-start rounded-full px-2 py-1 text-xs text-text-muted outline-none hover:bg-text/8 hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50"
            >
                {t('viewNotes', { count: person.note_count })}
                <ChevronRight aria-hidden={true} className="size-3.5 rtl:rotate-180" />
            </Link>
        </RecordSection>
    );
}
