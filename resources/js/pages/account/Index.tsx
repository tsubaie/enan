import { Form, Head, Link, usePage } from '@inertiajs/react';
import { useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { ChoiceSelect } from '@/components/ChoiceSelect';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogTitle } from '@/components/Dialog';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { AppShell } from '@/layouts/AppShell';
import { useDateTime } from '@/lib/format';
import type { SharedProps } from '@/types/shared';

import { useWrite } from '../admin/write';

type Account = { revision: number; name: string; email: string; role: 'admin' | 'member' };
type Session = {
    id: string;
    ip_address: string | null;
    user_agent: string | null;
    last_activity: string;
    current: boolean;
};
type Preference = { key: string; value: string | null; workspace: unknown };
type Props = {
    account: Account;
    person: { id: string; name: string } | null;
    preferences: Preference[];
    sessions: Session[];
};

// ACCT-B08, ported from Enan's AccountPage: what belongs to the signed-in person. The role and
// whether the account is active are not here: an account cannot change them (ACCT-I02).
export default function Index({ account, person, preferences, sessions }: Props) {
    const t = useTranslations('account');
    const c = useTranslations('common');
    const { user } = usePage<SharedProps>().props;

    return (
        <>
            <Head title={c('account')} />
            <div className="mx-auto max-w-2xl px-5 py-8 lg:px-8">
                <p className="mb-3 text-sm text-accent">{c('account')}</p>
                <h1 className="mb-8 text-2xl font-semibold">
                    <bdi>{account.name}</bdi>
                </h1>
                <Section title={t('identity')}>
                    <Identity account={account} person={person} />
                </Section>
                <Section title={t('signIn')}>
                    <div className="grid gap-6">
                        <EmailForm key={account.email} account={account} />
                        <PasswordForm />
                    </div>
                </Section>
                <Section title={t('sessions')} description={t('sessionsDescription')}>
                    <Sessions sessions={sessions} />
                </Section>
                <Section title={t('preferences')} description={t('preferencesDescription')}>
                    <Preferences preferences={preferences} />
                </Section>
                {user?.is_admin && (
                    <p className="mt-10 border-t pt-5 text-sm text-text-muted">
                        {t('workspaceElsewhere')}{' '}
                        <Link href="/admin/settings" className="text-accent underline-offset-4 hover:underline">
                            {c('admin')}
                        </Link>
                    </p>
                )}
            </div>
        </>
    );
}

Index.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;

function Section({ title, description, children }: { title: string; description?: string; children: ReactNode }) {
    return (
        <section className="mb-10 scroll-mt-20">
            <h2 className="mb-1 text-base font-medium">{title}</h2>
            {description && <p className="mb-4 text-sm text-text-muted">{description}</p>}
            <div className={description ? '' : 'mt-4'}>{children}</div>
        </section>
    );
}

/** The words for why the server refused a field. */
function useRefusal() {
    const errors = useTranslations('errors');

    return (reason: string | undefined) =>
        reason === undefined
            ? undefined
            : reason === 'rate_limited'
              ? errors('rate_limited')
              : reason === 'current_wrong'
                ? errors('unauthenticated')
                : reason === 'email_taken'
                  ? errors('email_taken')
                  : reason === 'conflict'
                    ? errors('conflict')
                    : errors('validation_failed');
}

// ACCT-B01: the name, and the directory record work is assigned to (ACCT-A05).
function Identity({ account, person }: Pick<Props, 'account' | 'person'>) {
    const t = useTranslations('account');
    const c = useTranslations('common');
    const refusal = useRefusal();
    const [name, setName] = useState(account.name);
    const dirty = name.trim() !== account.name && name.trim().length > 0;

    return (
        <div className="grid gap-4">
            <Form action="/account" method="patch" options={{ preserveScroll: true }}>
                {({ errors: failed, processing }) => (
                    <>
                        <input type="hidden" name="revision" value={account.revision} />
                        <Field label={t('name')} error={refusal(failed.name ?? failed.revision)}>
                            {(control) => (
                                <div className="flex items-center gap-2">
                                    <Input
                                        {...control}
                                        name="name"
                                        value={name}
                                        autoComplete="name"
                                        onChange={(event) => setName(event.target.value)}
                                    />
                                    <Button type="submit" disabled={!dirty || processing}>
                                        {processing ? c('saving') : c('save')}
                                    </Button>
                                </div>
                            )}
                        </Field>
                    </>
                )}
            </Form>
            <div className="grid gap-1 border-t pt-4 text-sm">
                <span className="text-text-muted">{t('linkedPerson')}</span>
                {person ? (
                    <Link
                        href={`/people?panel=${person.id}`}
                        className="text-accent underline-offset-4 hover:underline"
                    >
                        <bdi>{person.name}</bdi>
                    </Link>
                ) : (
                    <span className="text-text-muted">
                        {t('noLinkedPerson')}{' '}
                        <Link href="/people" className="text-accent underline-offset-4 hover:underline">
                            {c('people')}
                        </Link>
                    </span>
                )}
            </div>
        </div>
    );
}

const hint = (text: string) => <span className="text-xs font-light text-text-muted">{text}</span>;

// ACCT-B01: a new email needs the current password, asked for only once the address differs.
function EmailForm({ account }: { account: Account }) {
    const t = useTranslations('account');
    const c = useTranslations('common');
    const refusal = useRefusal();
    const [email, setEmail] = useState(account.email);
    const [current, setCurrent] = useState('');
    const dirty = email.trim().toLowerCase() !== account.email;

    return (
        <Form
            action="/account/email"
            method="put"
            className="grid gap-2"
            options={{ preserveScroll: true }}
            onSuccess={() => setCurrent('')}
        >
            {({ errors: failed, processing }) => (
                <>
                    <Field label={t('email')} error={refusal(failed.email)}>
                        {(control) => (
                            <>
                                <div className="flex items-center gap-2">
                                    <Input
                                        {...control}
                                        name="email"
                                        type="email"
                                        inputMode="email"
                                        dir="ltr"
                                        spellCheck={false}
                                        autoComplete="email"
                                        value={email}
                                        onChange={(event) => setEmail(event.target.value)}
                                    />
                                    <Button type="submit" disabled={!dirty || !current || processing}>
                                        {processing ? c('saving') : c('save')}
                                    </Button>
                                </div>
                                {hint(t('emailHint'))}
                            </>
                        )}
                    </Field>
                    {dirty && (
                        <Field label={t('currentPassword')} error={refusal(failed.current)}>
                            {(control) => (
                                <Input
                                    {...control}
                                    name="current"
                                    type="password"
                                    autoComplete="current-password"
                                    value={current}
                                    onChange={(event) => setCurrent(event.target.value)}
                                />
                            )}
                        </Field>
                    )}
                </>
            )}
        </Form>
    );
}

// ACCT-B02: a new password needs the current one, and signs every other device out.
function PasswordForm() {
    const t = useTranslations('account');
    const c = useTranslations('common');
    const refusal = useRefusal();
    const flash = usePage().flash as { sessions_ended?: unknown };
    const [ready, setReady] = useState(false);

    return (
        <Form
            action="/account/password"
            method="put"
            className="grid gap-3 border-t pt-6"
            options={{ preserveScroll: true }}
            resetOnSuccess
            onSuccess={() => setReady(false)}
            onInput={(event) => setReady(event.currentTarget.checkValidity())}
        >
            {({ errors: failed, processing, wasSuccessful }) => (
                <>
                    <Field label={t('currentPassword')} error={refusal(failed.current)}>
                        {(control) => (
                            <Input
                                {...control}
                                name="current"
                                type="password"
                                autoComplete="current-password"
                                required
                            />
                        )}
                    </Field>
                    <Field label={t('newPassword')} error={refusal(failed.password)}>
                        {(control) => (
                            <>
                                <Input
                                    {...control}
                                    name="password"
                                    type="password"
                                    autoComplete="new-password"
                                    required
                                    minLength={12}
                                />
                                {hint(t('passwordHint'))}
                            </>
                        )}
                    </Field>
                    <div className="flex items-center gap-3">
                        <Button type="submit" disabled={!ready || processing}>
                            {processing ? c('saving') : t('changePassword')}
                        </Button>
                        {wasSuccessful && (
                            <span role="status" className="text-sm text-text-muted">
                                {t('passwordChanged', {
                                    count: typeof flash.sessions_ended === 'number' ? flash.sessions_ended : 0,
                                })}
                            </span>
                        )}
                    </div>
                </>
            )}
        </Form>
    );
}

// ACCT-B03: where the account is signed in, with a way to sign any other device out.
function Sessions({ sessions }: { sessions: Session[] }) {
    const t = useTranslations('account');
    const c = useTranslations('common');
    const refusal = useRefusal();
    const when = useDateTime();
    const { send, pending } = useWrite();
    const [confirming, setConfirming] = useState(false);
    const rest = sessions.filter((session) => !session.current);

    return (
        <div className="grid min-w-0 gap-2">
            {sessions.map((session) => (
                <div
                    key={session.id}
                    className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1 rounded-lg border p-3 text-sm"
                >
                    <span className="w-full min-w-0 truncate sm:w-auto sm:flex-1" translate="no" dir="ltr">
                        {session.user_agent ?? session.ip_address ?? t('unknownDevice')}
                    </span>
                    {session.current && (
                        <span className="rounded-full bg-accent-soft px-2 py-0.5 text-xs text-accent">
                            {t('currentSession')}
                        </span>
                    )}
                    <span className="text-xs text-text-muted">
                        {t('lastSeen')} {when(session.last_activity)}
                    </span>
                    {!session.current && (
                        <Button
                            size="sm"
                            variant="outline"
                            disabled={pending}
                            onClick={() => send({ url: `/account/sessions/${session.id}`, method: 'delete' })}
                        >
                            {t('revoke')}
                        </Button>
                    )}
                </div>
            ))}
            {rest.length === 0 ? (
                <p className="text-sm text-text-muted">{t('noOtherSessions')}</p>
            ) : (
                <div>
                    <Button variant="outline" onClick={() => setConfirming(true)}>
                        {t('signOutOthers')}
                    </Button>
                    <Dialog open={confirming} onOpenChange={setConfirming}>
                        <DialogContent closeLabel={c('close')}>
                            <DialogTitle>{t('signOutOthers')}</DialogTitle>
                            <DialogDescription>{t('signOutOthersConfirm')}</DialogDescription>
                            {/* Signing every other device out asks for the password again: the server ends them by it. */}
                            <Form
                                action="/account/sessions"
                                method="delete"
                                className="grid gap-4"
                                options={{ preserveScroll: true }}
                                onSuccess={() => setConfirming(false)}
                            >
                                {({ errors: failed, processing }) => (
                                    <>
                                        <Field label={t('currentPassword')} error={refusal(failed.current)}>
                                            {(control) => (
                                                <Input
                                                    {...control}
                                                    name="current"
                                                    type="password"
                                                    autoComplete="current-password"
                                                    required
                                                />
                                            )}
                                        </Field>
                                        <DialogFooter>
                                            <Button variant="outline" onClick={() => setConfirming(false)}>
                                                {c('cancel')}
                                            </Button>
                                            <Button type="submit" disabled={processing}>
                                                {c('confirm')}
                                            </Button>
                                        </DialogFooter>
                                    </>
                                )}
                            </Form>
                        </DialogContent>
                    </Dialog>
                </div>
            )}
        </div>
    );
}

const INHERIT = 'inherit';

// ACCT-B04: each preference is the member's own, or follows the workspace.
function Preferences({ preferences }: { preferences: Preference[] }) {
    const t = useTranslations('account');
    const errors = useTranslations('errors');
    const { send, pending, errors: failed } = useWrite();
    const option = (value: string, label: string) => ({ value, label, text: label });
    const valueOf = (key: string) => preferences.find((one) => one.key === key)?.value ?? INHERIT;
    // The theme and the language are drawn by the server into the page's own tag, so they need a full load.
    const set = (key: string, value: string, reload: boolean) =>
        send({
            url: '/account/preferences',
            method: 'put',
            data: { key, value: value === INHERIT ? null : value },
            done: () => reload && location.reload(),
        });
    const row = (key: string, label: string, choices: [string, string][], reload: boolean) => (
        <Field label={label}>
            {(control) => (
                <ChoiceSelect
                    id={control.id}
                    label={label}
                    disabled={pending}
                    value={valueOf(key)}
                    items={[
                        option(INHERIT, t('workspaceDefault')),
                        ...choices.map(([value, text]) => option(value, text)),
                    ]}
                    onChange={(value) => set(key, value, reload)}
                />
            )}
        </Field>
    );

    return (
        <div className="grid gap-4">
            {row(
                'user.theme',
                t('theme'),
                [
                    ['dark', t('dark')],
                    ['light', t('light')],
                ],
                true,
            )}
            {row(
                'user.locale',
                t('locale'),
                [
                    ['en', t('english')],
                    ['ar', t('arabic')],
                ],
                true,
            )}
            {row(
                'user.numerals',
                t('numerals'),
                [
                    ['western', t('western')],
                    ['arabic', t('arabicNumerals')],
                ],
                false,
            )}
            {Object.keys(failed).length > 0 && <ErrorPanel>{errors('validation_failed')}</ErrorPanel>}
        </div>
    );
}
