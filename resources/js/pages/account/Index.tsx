import { Form, Head, Link, usePage } from '@inertiajs/react';
import {
    ArrowUpRight,
    KeyRound,
    Laptop,
    PlugZap,
    ShieldCheck,
    SlidersHorizontal,
    Smartphone,
    UserRound,
} from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import { Button } from '@/components/Button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogTitle } from '@/components/Dialog';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { Segmented } from '@/components/Segmented';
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
type Phone = { id: number; name: string; last_used_at: string | null; signed_in_at: string };
type Preference = { key: string; value: string | null };
type TwoFactorState = { enabled: boolean; can_enroll: boolean };
type Props = {
    /** MCP-B01: whether the office lets Claude connect. */
    connector: boolean;
    account: Account;
    two_factor?: TwoFactorState;
    person: { id: string; name: string } | null;
    preferences: Preference[];
    sessions: Session[];
    phones: Phone[];
};

const sheet = 'entity-surface overflow-hidden rounded-2xl border border-border/60 bg-bg/50 divide-y divide-text/[0.06]';
const rowClass = 'grid items-center gap-2 px-5 py-3.5 sm:grid-cols-[11rem_minmax(0,1fr)] sm:gap-4';
const labelClass = 'text-xs font-medium text-text-muted';
const inlineInput =
    'h-8 border-transparent bg-transparent px-2 text-sm shadow-none rtl:text-right ltr:text-left hover:bg-text/[0.04] focus-visible:border-border focus-visible:bg-bg/60 dark:bg-transparent dark:hover:bg-text/[0.04] dark:focus-visible:bg-bg/40';

// ACCT-B08, ported from Enan's AccountPage: what belongs to the signed-in person. The role and
// whether the account is active are not here: an account cannot change them (ACCT-I02).
export default function Index({ connector, account, two_factor, person, preferences, sessions, phones }: Props) {
    const t = useTranslations('account');
    const c = useTranslations('common');
    const m = useTranslations('mcp');
    const { user } = usePage<SharedProps>().props;

    return (
        <>
            <Head title={c('account')} />
            <div className="account-page max-w-3xl px-5 py-8 lg:px-8">
                {/* Profile hero card */}
                <div className="entity-surface mb-8 flex flex-wrap items-center gap-4 rounded-2xl border border-border/60 bg-bg/50 p-5">
                    <Avatar name={account.name} size="lg" />
                    <div className="min-w-0 flex-1">
                        <p className="text-xs font-medium text-accent">{c('account')}</p>
                        <h1 className="truncate text-xl font-semibold text-text">
                            <bdi>{account.name}</bdi>
                        </h1>
                        <p className="truncate text-start text-xs text-text-muted">
                            <bdi dir="ltr">{account.email}</bdi>
                        </p>
                    </div>
                    {user?.can_administer && (
                        <Link
                            href="/admin/settings"
                            className="inline-flex min-h-10 shrink-0 items-center gap-1.5 rounded-full bg-text/[0.06] px-3.5 text-xs font-medium text-text-muted ring-1 ring-text/[0.08] transition-colors hover:bg-text/[0.1] hover:text-text"
                        >
                            {c('admin')}
                            <ArrowUpRight className="size-3.5" aria-hidden={true} />
                        </Link>
                    )}
                </div>

                <div className="grid gap-8">
                    <Section icon={UserRound} title={t('identity')}>
                        <Identity account={account} person={person} />
                    </Section>

                    <Section icon={ShieldCheck} title={t('signIn')}>
                        <div className={sheet}>
                            <EmailRow key={account.email} account={account} />
                            <PasswordRow connector={connector} />
                            {(two_factor?.enabled || two_factor?.can_enroll) && (
                                <div className={rowClass}>
                                    <span className={labelClass}>{t('twoFactor')}</span>
                                    <div className="flex flex-wrap items-center justify-between gap-2 px-2">
                                        <span className="text-sm text-text-muted">
                                            {two_factor.enabled ? t('twoFactorEnabled') : t('twoFactorDisabled')}
                                        </span>
                                        <Link
                                            href="/account/two-factor"
                                            className="inline-flex h-8 items-center gap-1 rounded-full border border-border px-3.5 text-xs font-medium text-text hover:bg-text/[0.04]"
                                        >
                                            {t('twoFactorManage')}
                                            <ArrowUpRight className="size-3.5" aria-hidden={true} />
                                        </Link>
                                    </div>
                                </div>
                            )}
                        </div>
                    </Section>

                    <Section
                        icon={SlidersHorizontal}
                        title={t('preferences')}
                        description={t('preferencesDescription')}
                    >
                        <Preferences preferences={preferences} />
                    </Section>

                    <Section icon={Laptop} title={t('sessions')} description={t('sessionsDescription')}>
                        <Sessions sessions={sessions} phones={phones} />
                    </Section>

                    {connector && (
                        <Section icon={PlugZap} title={m('connectionsTitle')} description={m('connectionsDescription')}>
                            <div className={sheet}>
                                <Link
                                    href="/account/connections"
                                    className="flex items-center justify-between gap-3 px-5 py-3.5 text-sm text-text hover:bg-text/[0.03]"
                                >
                                    {m('connectionsLink')}
                                    <ArrowUpRight className="size-3.5 text-text-muted" aria-hidden={true} />
                                </Link>
                            </div>
                        </Section>
                    )}
                </div>
            </div>
        </>
    );
}

Index.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;

function Section({
    icon: Icon,
    title,
    description,
    children,
}: {
    icon: typeof UserRound;
    title: string;
    description?: string;
    children: ReactNode;
}) {
    return (
        <section className="min-w-0 scroll-mt-20">
            <div className="mb-3 flex items-center gap-2 px-1">
                <Icon className="size-4 text-text-muted" aria-hidden={true} />
                <div className="min-w-0">
                    <h2 className="text-base font-semibold text-text">{title}</h2>
                    {description && <p className="text-sm leading-relaxed text-text-muted">{description}</p>}
                </div>
            </div>
            {children}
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
        <div className={sheet}>
            <Form action="/account" method="patch" options={{ preserveScroll: true }}>
                {({ errors: failed, processing }) => (
                    <div className={rowClass}>
                        <input type="hidden" name="revision" value={account.revision} />
                        <label htmlFor="account-name" className={labelClass}>
                            {t('name')}
                        </label>
                        <div className="grid gap-1.5">
                            <div className="flex items-center gap-2">
                                <Input
                                    id="account-name"
                                    name="name"
                                    value={name}
                                    autoComplete="name"
                                    className={inlineInput}
                                    onChange={(event) => setName(event.target.value)}
                                />
                                {dirty && (
                                    <Button
                                        type="submit"
                                        size="sm"
                                        className="h-8 shrink-0 rounded-full px-3.5 text-xs"
                                        disabled={processing}
                                    >
                                        {processing ? c('saving') : c('save')}
                                    </Button>
                                )}
                            </div>
                            {(failed.name ?? failed.revision) && (
                                <p role="alert" className="px-2 text-xs text-danger">
                                    {refusal(failed.name ?? failed.revision)}
                                </p>
                            )}
                        </div>
                    </div>
                )}
            </Form>

            <div className={rowClass}>
                <span className={labelClass}>{t('linkedPerson')}</span>
                <div className="px-2 text-sm">
                    {person ? (
                        <Link
                            href={`/people?panel=${person.id}`}
                            className="inline-flex items-center gap-1 font-medium text-accent underline-offset-4 hover:underline"
                        >
                            <bdi>{person.name}</bdi>
                            <ArrowUpRight className="size-3.5" aria-hidden={true} />
                        </Link>
                    ) : (
                        <span className="text-xs text-text-muted">
                            {t('noLinkedPerson')}{' '}
                            <Link href="/people" className="font-medium text-accent underline-offset-4 hover:underline">
                                {c('people')}
                            </Link>
                        </span>
                    )}
                </div>
            </div>
        </div>
    );
}

// ACCT-B01: a new email needs the current password, asked for only once the address differs.
function EmailRow({ account }: { account: Account }) {
    const t = useTranslations('account');
    const c = useTranslations('common');
    const refusal = useRefusal();
    const [email, setEmail] = useState(account.email);
    const [current, setCurrent] = useState('');
    const dirty = email.trim().toLowerCase() !== account.email;

    return (
        <Form action="/account/email" method="put" options={{ preserveScroll: true }} onSuccess={() => setCurrent('')}>
            {({ errors: failed, processing }) => (
                <div className={rowClass}>
                    <div className="self-start sm:pt-1.5">
                        <label htmlFor="account-email" className={labelClass}>
                            {t('email')}
                        </label>
                    </div>
                    <div className="grid gap-2">
                        <div className="flex items-center gap-2">
                            <Input
                                id="account-email"
                                name="email"
                                type="email"
                                inputMode="email"
                                dir="ltr"
                                spellCheck={false}
                                autoComplete="email"
                                value={email}
                                className={inlineInput}
                                onChange={(event) => setEmail(event.target.value)}
                            />
                        </div>
                        <p className="px-2 text-xs text-text-muted/80">{t('emailHint')}</p>
                        {failed.email && (
                            <p role="alert" className="px-2 text-xs text-danger">
                                {refusal(failed.email)}
                            </p>
                        )}
                        {dirty && (
                            <div className="mt-1 grid gap-2 rounded-xl bg-text/[0.03] p-3 ring-1 ring-text/[0.08]">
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
                                <div className="flex items-center justify-end gap-2">
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        className="h-8 rounded-full px-3 text-xs"
                                        onClick={() => {
                                            setEmail(account.email);
                                            setCurrent('');
                                        }}
                                    >
                                        {c('cancel')}
                                    </Button>
                                    <Button
                                        type="submit"
                                        size="sm"
                                        className="h-8 rounded-full px-3.5 text-xs"
                                        disabled={!current || processing}
                                    >
                                        {processing ? c('saving') : c('save')}
                                    </Button>
                                </div>
                            </div>
                        )}
                    </div>
                </div>
            )}
        </Form>
    );
}

// ACCT-B02: a new password needs the current one, and signs every other device out.
export function PasswordRow({ connector }: { connector: boolean }) {
    const t = useTranslations('account');
    const c = useTranslations('common');
    const m = useTranslations('mcp');
    const refusal = useRefusal();
    const [open, setOpen] = useState(false);
    const [ready, setReady] = useState(false);
    const [savedCount, setSavedCount] = useState<number | null>(null);

    return (
        <div className={rowClass}>
            <div className="self-start sm:pt-1">
                <span className={labelClass}>{t('newPassword')}</span>
            </div>
            <div className="grid gap-3">
                {!open ? (
                    <div className="flex flex-wrap items-center justify-between gap-2 px-2">
                        <span className="flex items-center gap-2 text-sm tracking-widest text-text-muted">
                            <KeyRound className="size-3.5 text-text-muted/70" aria-hidden={true} />
                            ••••••••••••
                        </span>
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            className="h-8 rounded-full px-3.5 text-xs"
                            onClick={() => {
                                setSavedCount(null);
                                setOpen(true);
                            }}
                        >
                            {t('changePassword')}
                        </Button>
                    </div>
                ) : (
                    <Form
                        action="/account/password"
                        method="put"
                        className="grid gap-3 rounded-xl bg-text/[0.03] p-3.5 ring-1 ring-text/[0.08]"
                        options={{ preserveScroll: true }}
                        resetOnSuccess
                        onSuccess={(page) => {
                            const ended = (page.flash as { sessions_ended?: unknown } | undefined)?.sessions_ended;

                            setReady(false);
                            setOpen(false);
                            setSavedCount(typeof ended === 'number' ? ended : 0);
                        }}
                        onInput={(event) => setReady(event.currentTarget.checkValidity())}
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
                                            <span className="text-xs font-light text-text-muted">
                                                {t('passwordHint')}
                                            </span>
                                        </>
                                    )}
                                </Field>
                                <div className="flex items-center justify-end gap-2">
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        className="h-8 rounded-full px-3 text-xs"
                                        onClick={() => {
                                            setOpen(false);
                                            setReady(false);
                                        }}
                                    >
                                        {c('cancel')}
                                    </Button>
                                    <Button
                                        type="submit"
                                        size="sm"
                                        className="h-8 rounded-full px-3.5 text-xs"
                                        disabled={!ready || processing}
                                    >
                                        {processing ? c('saving') : t('changePassword')}
                                    </Button>
                                </div>
                            </>
                        )}
                    </Form>
                )}
                {savedCount !== null && (
                    <span role="status" className="px-2 text-xs text-success">
                        {t('passwordChanged', { count: savedCount })}
                        {/* MCP-B11: a new password leaves Claude connected, so whoever suspects misuse is shown where. */}
                        {connector && (
                            <>
                                {' '}
                                <Link href="/account/connections" className="underline underline-offset-2">
                                    {m('connectionsLink')}
                                </Link>
                            </>
                        )}
                    </span>
                )}
            </div>
        </div>
    );
}

// ACCT-B03: where the account is signed in, with a way to sign any other device out.
export function Sessions({ sessions, phones }: Pick<Props, 'sessions' | 'phones'>) {
    const t = useTranslations('account');
    const c = useTranslations('common');
    const refusal = useRefusal();
    const when = useDateTime();
    const { send, pending } = useWrite();
    const [confirming, setConfirming] = useState(false);
    const others = phones.length + sessions.filter((session) => !session.current).length;

    return (
        <div className={sheet}>
            {sessions.map((session) => (
                <div key={session.id} className="flex min-w-0 flex-wrap items-center gap-3 px-5 py-3.5 text-sm">
                    <Laptop className="size-4 shrink-0 text-text-muted" aria-hidden={true} />
                    <div className="min-w-0 flex-1">
                        <p className="truncate text-start text-xs font-medium text-text" translate="no">
                            <bdi dir="ltr">{session.user_agent ?? session.ip_address ?? t('unknownDevice')}</bdi>
                        </p>
                        <p className="mt-0.5 text-xs text-text-muted">
                            {t('lastSeen')} {when(session.last_activity)}
                        </p>
                    </div>
                    {session.current ? (
                        <span className="rounded-full bg-accent-soft px-2.5 py-0.5 text-xs font-medium text-accent">
                            {t('currentSession')}
                        </span>
                    ) : (
                        <Button
                            size="sm"
                            variant="outline"
                            className="h-7 rounded-full px-3 text-xs"
                            disabled={pending}
                            onClick={() => send({ url: `/account/sessions/${session.id}`, method: 'delete' })}
                        >
                            {t('revoke')}
                        </Button>
                    )}
                </div>
            ))}
            {/* MOBILE-B13: the phones, beside the browsers. */}
            {phones.map((phone) => (
                <div key={phone.id} className="flex min-w-0 flex-wrap items-center gap-3 px-5 py-3.5 text-sm">
                    <Smartphone className="size-4 shrink-0 text-text-muted" aria-hidden={true} />
                    <div className="min-w-0 flex-1">
                        <p className="truncate text-start text-xs font-medium text-text" translate="no">
                            <bdi>{phone.name}</bdi>
                        </p>
                        <p className="mt-0.5 text-xs text-text-muted">
                            {phone.last_used_at ? t('lastSeen') : t('unusedSince')}{' '}
                            {when(phone.last_used_at ?? phone.signed_in_at)}
                        </p>
                    </div>
                    <Button
                        size="sm"
                        variant="outline"
                        className="h-7 rounded-full px-3 text-xs"
                        disabled={pending}
                        onClick={() => send({ url: `/account/phones/${phone.id}`, method: 'delete' })}
                    >
                        {t('revoke')}
                    </Button>
                </div>
            ))}
            {phones.length > 0 && <p className="px-5 py-3 text-xs text-text-muted">{t('phoneNote')}</p>}
            <div className="flex items-center justify-between gap-3 px-5 py-3">
                {others === 0 ? (
                    <p className="text-xs text-text-muted">{t('noOtherSessions')}</p>
                ) : (
                    <>
                        <p className="text-xs text-text-muted">{t('sessionsDescription')}</p>
                        <Button
                            size="sm"
                            variant="outline"
                            className="h-8 shrink-0 rounded-full px-3.5 text-xs"
                            onClick={() => setConfirming(true)}
                        >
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
                    </>
                )}
            </div>
        </div>
    );
}

const INHERIT = 'inherit';

// ACCT-B04: each preference is the member's own, or follows the workspace — instant-save toggles.
function Preferences({ preferences }: { preferences: Preference[] }) {
    const t = useTranslations('account');
    const errors = useTranslations('errors');
    const { assistant_chat_enabled } = usePage<SharedProps>().props;
    const { send, pending, errors: failed } = useWrite();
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
        <div className={rowClass}>
            <span className={labelClass}>{label}</span>
            <div className={pending ? 'pointer-events-none opacity-60' : undefined}>
                <Segmented
                    label={label}
                    value={valueOf(key)}
                    options={[
                        { value: INHERIT, label: t('workspaceDefault') },
                        ...choices.map(([value, text]) => ({ value, label: text })),
                    ]}
                    className="grid w-full max-w-md grid-cols-3 [&_label]:h-7 [&_label]:justify-center [&_label]:px-2 [&_label]:text-xs"
                    onChange={(value) => set(key, value, reload)}
                />
            </div>
        </div>
    );

    return (
        <div className="grid gap-3">
            <div className={sheet}>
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
                {assistant_chat_enabled && (
                    <div className={rowClass}>
                        <span className={labelClass}>{t('assistantButton')}</span>
                        <div className={pending ? 'pointer-events-none opacity-60' : undefined}>
                            <Segmented
                                label={t('assistantButton')}
                                value={valueOf('user.assistant_button') === 'hidden' ? 'hidden' : 'shown'}
                                options={[
                                    { value: 'shown', label: t('assistantButtonShown') },
                                    { value: 'hidden', label: t('assistantButtonHidden') },
                                ]}
                                className="grid w-full max-w-md grid-cols-2 [&_label]:h-7 [&_label]:justify-center [&_label]:px-2 [&_label]:text-xs"
                                onChange={(value) => set('user.assistant_button', value, false)}
                            />
                        </div>
                    </div>
                )}
            </div>
            {Object.keys(failed).length > 0 && <ErrorPanel>{errors('validation_failed')}</ErrorPanel>}
        </div>
    );
}
