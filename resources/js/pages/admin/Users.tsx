import { Form, Head, usePage } from '@inertiajs/react';
import { Plus } from 'lucide-react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import { Button } from '@/components/Button';
import { ChoiceSelect } from '@/components/ChoiceSelect';
import { Dialog, DialogContent, DialogTitle } from '@/components/Dialog';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { adminLayout } from '@/layouts/AdminLayout';
import { cn } from '@/lib/cn';
import type { SharedProps } from '@/types/shared';

import { panel } from './types';
import { useWrite } from './write';

type Role = 'admin' | 'member';
type AccessScope = 'own' | 'all';
type Member = {
    id: string;
    revision: number;
    name: string;
    email: string;
    role: Role;
    access_scope: AccessScope;
    is_active: boolean;
    person: { id: string; name: string } | null;
};
type Person = { id: string; full_name: string; email: string | null; user_id: string | null };
type DirectoryChoice = 'create' | 'link' | 'none';
type Props = { members: Member[]; people?: Person[] };

const NONE = 'none';

// ADMIN-B03, ported from Enan's UsersPage: who is in the workspace, Add member with a temporary
// password shown once, and Edit for the name, the role and whether the member is active.
export default function Users({ members, people }: Props) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const [selected, setSelected] = useState<string | null>(null);
    const [adding, setAdding] = useState(false);
    const member = members.find((one) => one.id === selected);

    return (
        <>
            <Head title={t('users')} />
            <div className="max-w-3xl">
                <div className="mb-5 flex flex-wrap items-center justify-between gap-3">
                    <p className="text-sm font-light text-text-muted">{t('usersDescription')}</p>
                    <Button
                        size="sm"
                        className="h-8 gap-1.5 rounded-full px-3.5 text-xs"
                        onClick={() => setAdding(true)}
                    >
                        <Plus className="size-3.5" aria-hidden={true} />
                        {t('addUser')}
                    </Button>
                </div>
                <ul className={panel}>
                    {members.map((one) => (
                        <li
                            key={one.id}
                            className="flex flex-wrap items-center justify-between gap-3 px-5 py-3.5 transition-colors hover:bg-text/[0.02]"
                        >
                            <div className="flex min-w-0 items-center gap-3">
                                <Avatar name={one.name} size="sm" />
                                <div className="min-w-0">
                                    <p dir="auto" className="truncate text-sm font-medium text-text">
                                        {one.name}
                                    </p>
                                    <p className="truncate text-start text-xs text-text-muted">
                                        <bdi dir="ltr">{one.email}</bdi>
                                    </p>
                                </div>
                            </div>
                            <div className="flex w-full items-center gap-2 sm:w-auto sm:shrink-0">
                                <span
                                    className={cn(
                                        'inline-flex h-6 items-center rounded-full px-2.5 text-xs font-medium',
                                        one.role === 'admin'
                                            ? 'bg-accent/12 text-accent'
                                            : 'bg-text/[0.06] text-text-muted',
                                    )}
                                >
                                    {t(one.role)}
                                </span>
                                <span
                                    className={cn(
                                        'inline-flex h-6 items-center rounded-full px-2.5 text-xs',
                                        one.is_active ? 'bg-success/12 text-success' : 'bg-text/[0.06] text-text-muted',
                                    )}
                                >
                                    {one.is_active ? c('active') : c('inactive')}
                                </span>
                                <Button
                                    size="sm"
                                    variant="outline"
                                    className="ms-auto h-7 rounded-full px-3 text-xs sm:ms-0"
                                    onClick={() => setSelected(one.id)}
                                >
                                    {c('edit')}
                                </Button>
                            </div>
                        </li>
                    ))}
                </ul>
            </div>
            <Dialog open={adding} onOpenChange={setAdding}>
                <DialogContent closeLabel={c('close')}>
                    <DialogTitle>{t('addUser')}</DialogTitle>
                    {adding && <NewMember people={people} />}
                </DialogContent>
            </Dialog>
            <Dialog open={Boolean(member)} onOpenChange={(open) => !open && setSelected(null)}>
                <DialogContent closeLabel={c('close')}>
                    <DialogTitle>{c('edit')}</DialogTitle>
                    {member && <EditMember key={member.id} member={member} people={people ?? []} />}
                </DialogContent>
            </Dialog>
        </>
    );
}

Users.layout = adminLayout;

function useRoles() {
    const t = useTranslations('admin');

    return [
        { value: 'member' as const, label: t('member'), text: t('member') },
        { value: 'admin' as const, label: t('admin'), text: t('admin') },
    ];
}

function useScopes() {
    const t = useTranslations('admin');

    return [
        { value: 'own' as const, label: t('scopeOwn'), text: t('scopeOwn') },
        { value: 'all' as const, label: t('scopeAll'), text: t('scopeAll') },
    ];
}

/** ADMIN-B03: the password is shown once: it lives only in the answer to the request that made it. */
function TemporaryPassword({ password }: { password: string }) {
    const t = useTranslations('admin');

    return (
        <div className="grid gap-3">
            <p>{t('temporaryPassword')}</p>
            <code className="rounded-lg bg-surface-raised p-4 break-all" dir="ltr">
                {password}
            </code>
        </div>
    );
}

function useTemporaryPassword() {
    const flash = usePage().flash as { temporary_password?: unknown };

    return typeof flash.temporary_password === 'string' ? flash.temporary_password : null;
}

export function NewMember({ people }: { people?: Person[] }) {
    const t = useTranslations('admin');
    const a = useTranslations('auth');
    const c = useTranslations('common');
    const errors = useTranslations('errors');
    const roles = useRoles();
    const scopes = useScopes();
    const unlinked = people?.filter((person) => person.user_id === null) ?? [];
    const [directory, setDirectory] = useState<DirectoryChoice>('create');
    const [personId, setPersonId] = useState('');
    const [name, setName] = useState('');
    const [email, setEmail] = useState('');
    const [role, setRole] = useState<Role>('member');
    const [accessScope, setAccessScope] = useState<AccessScope>('own');
    const [done, setDone] = useState(false);
    const password = useTemporaryPassword();

    if (done && password) {
        return <TemporaryPassword password={password} />;
    }

    const directoryChoices: { value: DirectoryChoice; label: string; text: string }[] = [
        { value: 'create', label: t('directoryCreate'), text: t('directoryCreate') },
        { value: 'link', label: t('directoryLink'), text: t('directoryLink') },
        { value: 'none', label: t('directoryNone'), text: t('directoryNone') },
    ];
    const pickPerson = (nextId: string) => {
        setPersonId(nextId);
        const chosen = unlinked.find((person) => person.id === nextId);

        if (chosen) {
            setName(chosen.full_name);
            setEmail(chosen.email ?? '');
        }
    };

    return (
        <Form
            action="/admin/users"
            method="post"
            className="grid gap-4"
            options={{ preserveScroll: true, preserveState: true }}
            onSuccess={() => setDone(true)}
        >
            {({ errors: failed, processing }) => (
                <>
                    <Field label={t('directoryProfile')}>
                        {(control) => (
                            <ChoiceSelect
                                id={control.id}
                                name="directory"
                                label={t('directoryProfile')}
                                items={directoryChoices}
                                value={directory}
                                onChange={(next) => {
                                    setDirectory(next);
                                    if (next !== 'link') {
                                        setPersonId('');
                                    }
                                }}
                            />
                        )}
                    </Field>
                    {directory === 'link' && (
                        <Field label={t('linkedPerson')} error={failed.person_id && errors('rule_violation')}>
                            {(control) =>
                                people === undefined ? (
                                    <p className="text-sm text-text-muted">{c('loading')}</p>
                                ) : unlinked.length > 0 ? (
                                    <ChoiceSelect
                                        id={control.id}
                                        name="person_id"
                                        label={t('linkedPerson')}
                                        items={[
                                            { value: '', label: t('choosePerson'), text: t('choosePerson') },
                                            ...unlinked.map((person) => ({
                                                value: person.id,
                                                label: person.full_name,
                                                text: person.full_name,
                                            })),
                                        ]}
                                        value={personId}
                                        onChange={pickPerson}
                                    />
                                ) : (
                                    <p className="text-sm text-text-muted">{t('noUnlinkedPeople')}</p>
                                )
                            }
                        </Field>
                    )}
                    <Field label={t('name')} error={failed.name && errors('validation_failed')}>
                        {(control) => (
                            <Input
                                name="name"
                                value={name}
                                onChange={(event) => setName(event.target.value)}
                                required
                                {...control}
                            />
                        )}
                    </Field>
                    <Field
                        label={a('email')}
                        error={
                            failed.email && (failed.email === 'email_taken' ? errors('email_taken') : a('emailInvalid'))
                        }
                    >
                        {(control) => (
                            <Input
                                name="email"
                                type="email"
                                value={email}
                                onChange={(event) => setEmail(event.target.value)}
                                required
                                {...control}
                            />
                        )}
                    </Field>
                    <Field label={t('role')}>
                        {(control) => (
                            <ChoiceSelect
                                id={control.id}
                                name="role"
                                label={t('role')}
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
                    <Button disabled={processing || (directory === 'link' && !personId)} type="submit">
                        {processing ? c('saving') : t('addUser')}
                    </Button>
                </>
            )}
        </Form>
    );
}

function EditMember({ member, people }: { member: Member; people: Person[] }) {
    const t = useTranslations('admin');
    const a = useTranslations('account');
    const c = useTranslations('common');
    const errors = useTranslations('errors');
    const roles = useRoles();
    const scopes = useScopes();
    const { send, pending, errors: failed } = useWrite();
    const [name, setName] = useState(member.name);
    const [role, setRole] = useState(member.role);
    const [accessScope, setAccessScope] = useState<AccessScope>(member.access_scope);
    const [active, setActive] = useState(member.is_active);
    const [saved, setSaved] = useState(false);
    // The flash may still hold another member's password, so it shows only after this dialog's own reset.
    const [reset, setReset] = useState(false);
    const password = useTemporaryPassword();
    // One's own password changes on the account page: a reset here would sign its owner out unseen.
    const own = usePage<SharedProps>().props.user?.email === member.email;
    // ADMIN-B04: the last active administrator cannot be demoted or deactivated. ACCT-B07: nor anyone themselves.
    const refusal =
        failed.role || failed.person_id || failed.is_active
            ? errors('rule_violation')
            : failed.revision
              ? errors('conflict')
              : Object.keys(failed).length > 0
                ? errors('validation_failed')
                : null;

    return (
        <div className="grid gap-4">
            <Field label={t('name')}>
                {(control) => <Input {...control} value={name} onChange={(event) => setName(event.target.value)} />}
            </Field>
            <Field label={t('role')}>
                {(control) => (
                    <ChoiceSelect id={control.id} label={t('role')} items={roles} value={role} onChange={setRole} />
                )}
            </Field>
            {role === 'member' && (
                <Field label={t('accessScope')}>
                    {(control) => (
                        <ChoiceSelect
                            id={control.id}
                            label={t('accessScope')}
                            items={scopes}
                            value={accessScope}
                            onChange={setAccessScope}
                        />
                    )}
                </Field>
            )}
            <Button variant="secondary" aria-pressed={active} onClick={() => setActive(!active)}>
                {active ? c('active') : c('inactive')}
            </Button>
            {refusal && <ErrorPanel>{refusal}</ErrorPanel>}
            <Button
                disabled={pending}
                onClick={() =>
                    send({
                        url: `/admin/users/${member.id}`,
                        method: 'patch',
                        data: {
                            revision: member.revision,
                            name,
                            role,
                            access_scope: role === 'admin' ? 'all' : accessScope,
                            is_active: active,
                        },
                        done: () => setSaved(true),
                    })
                }
            >
                {pending ? c('saving') : c('save')}
            </Button>
            {saved && <p role="status">{c('saved')}</p>}
            {/* ADMIN-B06: a member is linked to one directory record, and a record to one member. */}
            <div className="grid gap-4 border-t pt-4">
                <Field label={a('linkedPerson')}>
                    {(control) => (
                        <ChoiceSelect
                            id={control.id}
                            label={a('linkedPerson')}
                            disabled={pending}
                            value={member.person?.id ?? NONE}
                            items={[
                                { value: NONE, text: t('settingsPrincipalNone'), label: t('settingsPrincipalNone') },
                                ...(member.person && !people.some((person) => person.id === member.person?.id)
                                    ? [{ id: member.person.id, full_name: member.person.name }]
                                    : []
                                )
                                    .concat(people)
                                    .map((person) => ({
                                        value: person.id,
                                        text: person.full_name,
                                        label: <bdi>{person.full_name}</bdi>,
                                    })),
                            ]}
                            onChange={(next) =>
                                send({
                                    url: `/admin/users/${member.id}/person`,
                                    method: 'put',
                                    data: { person_id: next === NONE ? null : next },
                                })
                            }
                        />
                    )}
                </Field>
                {/* ADMIN-B03: a new temporary password, shown once. */}
                {!own && (
                    <Button
                        variant="outline"
                        disabled={pending}
                        onClick={() =>
                            send({
                                url: `/admin/users/${member.id}/password-reset`,
                                method: 'post',
                                done: () => setReset(true),
                            })
                        }
                    >
                        {a('newPassword')}
                    </Button>
                )}
                {reset && password && <TemporaryPassword password={password} />}
            </div>
        </div>
    );
}
