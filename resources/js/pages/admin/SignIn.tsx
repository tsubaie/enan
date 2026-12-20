import { Form, Head, Link } from '@inertiajs/react';
import { CircleCheck, CircleDashed } from 'lucide-react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Checkbox } from '@/components/Checkbox';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { Property, PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { adminLayout } from '@/layouts/AdminLayout';
import { cn } from '@/lib/cn';

import { useWrite } from './write';

type Method = 'password' | 'code' | 'google' | 'passkey';
type Status = { chosen: Method[]; available: Record<Method, boolean>; enabled: Method[] };
export type GoogleStatus = { source: 'saved' | 'environment' | 'none'; client_id: string | null; has_secret: boolean };
type Props = { methods: Status; google: GoogleStatus; google_redirect: string };

const offered: Method[] = ['password', 'code', 'google', 'passkey'];
const googleSourceKey = { saved: 'googleSaved', environment: 'googleFromServer', none: 'googleNotSetUp' } as const;

// ADMIN-B64, ported from Enan's SignInPage: which ways in the login page offers. A method that is
// not set up cannot be ticked, and the last one that is on cannot be turned off.
export default function SignIn({ methods, google, google_redirect }: Props) {
    const t = useTranslations('admin');
    const errors = useTranslations('errors');
    const { send, pending, errors: failed } = useWrite();
    const [saved, setSaved] = useState(false);
    const toggle = (method: Method, on: boolean) =>
        send({
            url: '/admin/signin',
            method: 'put',
            data: { methods: on ? [...methods.chosen, method] : methods.chosen.filter((one) => one !== method) },
            done: () => setSaved(true),
        });

    return (
        <>
            <Head title={t('signin')} />
            <div className="w-full">
                <RecordSection title={t('signInMethods')}>
                    <p className="px-1 text-sm leading-relaxed text-text-muted">{t('signInMethodsHelp')}</p>
                    <PropertySheet>
                        {offered.map((method) => (
                            <MethodRow
                                key={method}
                                method={method}
                                status={methods}
                                disabled={pending}
                                onChange={(on) => toggle(method, on)}
                            />
                        ))}
                    </PropertySheet>
                    {Object.keys(failed).length > 0 && <ErrorPanel>{errors('rule_violation')}</ErrorPanel>}
                    {saved && !pending && (
                        <p role="status" className="px-1 text-xs font-medium text-success">
                            {t('signInSaved')}
                        </p>
                    )}
                </RecordSection>
                <GoogleClientSection status={google} redirectUri={google_redirect} />
            </div>
        </>
    );
}

SignIn.layout = adminLayout;

// ADMIN-B65: the Google OAuth client saved here (taking the place of the server's environment)
// plus the callback URI that must be registered in Google Cloud Console.
export function GoogleClientSection({ status, redirectUri }: { status: GoogleStatus; redirectUri: string }) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const remove = useWrite();
    const [saved, setSaved] = useState(false);
    const ready = status.source !== 'none' && status.has_secret;
    const unreadable = status.source === 'saved' && !status.has_secret;
    const Icon = ready ? CircleCheck : CircleDashed;

    return (
        <RecordSection title={t('googleClient')}>
            <p className="px-1 text-sm leading-relaxed text-text-muted">
                {status.source === 'environment' ? t('googleFromEnv') : t('googleHelp')}
            </p>
            <PropertySheet>
                <Property label={t('mailStatusLabel')}>
                    <span
                        className={cn(
                            'inline-flex items-center gap-1.5 text-sm',
                            ready ? 'text-success' : 'text-text-muted',
                        )}
                    >
                        <Icon className="size-4" aria-hidden={true} />
                        {t(googleSourceKey[status.source])}
                    </span>
                </Property>
                <Property label={t('googleRedirect')} quiet>
                    <code
                        dir="ltr"
                        className="inline-block rounded-lg bg-text/[0.06] px-2 py-1 font-mono text-xs break-all"
                    >
                        {redirectUri}
                    </code>
                </Property>
            </PropertySheet>
            {unreadable && (
                <p role="alert" className="px-1 text-nav font-normal text-danger">
                    {t('googleError_credentials')}
                </p>
            )}
            <Form
                action="/admin/signin/google"
                method="put"
                className="entity-surface grid gap-4 rounded-2xl border border-border/60 bg-bg/50 p-5"
                options={{ preserveScroll: true }}
                resetOnSuccess={['client_secret']}
                onStart={() => setSaved(false)}
                onSuccess={() => setSaved(true)}
            >
                {({ errors: failed, processing }) => (
                    <>
                        <Field label={t('googleClientId')} error={failed.client_id && t('googleClientIdInvalid')}>
                            {(control) => (
                                <Input
                                    key={`${status.source}:${status.client_id ?? ''}`}
                                    name="client_id"
                                    dir="ltr"
                                    required
                                    autoComplete="off"
                                    defaultValue={status.client_id ?? ''}
                                    {...control}
                                />
                            )}
                        </Field>
                        <Field
                            label={t('googleClientSecret')}
                            error={failed.client_secret && t('googleClientSecretRequired')}
                        >
                            {(control) => (
                                <>
                                    <Input
                                        name="client_secret"
                                        dir="ltr"
                                        type="password"
                                        autoComplete="new-password"
                                        required={!status.has_secret}
                                        {...control}
                                    />
                                    {status.has_secret && (
                                        <span className="text-sm font-normal text-text-muted">
                                            {t('googleSecretKept')}
                                        </span>
                                    )}
                                </>
                            )}
                        </Field>
                        <div className="flex flex-wrap items-center gap-2 pt-1">
                            <Button
                                type="submit"
                                size="sm"
                                className="h-8 rounded-full px-4 text-xs"
                                disabled={processing}
                            >
                                {processing ? c('saving') : c('save')}
                            </Button>
                            {status.source === 'saved' && (
                                <Button
                                    variant="ghost"
                                    size="sm"
                                    className="h-8 rounded-full px-3 text-xs text-danger hover:text-danger"
                                    disabled={remove.pending}
                                    onClick={() =>
                                        remove.send({
                                            url: '/admin/signin/google',
                                            method: 'delete',
                                            done: () => setSaved(false),
                                        })
                                    }
                                >
                                    {t('googleRemove')}
                                </Button>
                            )}
                            {saved && !processing && (
                                <p role="status" className="text-xs font-medium text-success">
                                    {c('saved')}
                                </p>
                            )}
                        </div>
                    </>
                )}
            </Form>
        </RecordSection>
    );
}

export function MethodRow({
    method,
    status,
    disabled,
    onChange,
}: {
    method: Method;
    status: Status;
    disabled: boolean;
    onChange: (on: boolean) => void;
}) {
    const t = useTranslations('admin');
    const chosen = status.chosen.includes(method);
    const available = status.available[method];
    const last = chosen && status.enabled.length === 1 && status.enabled.includes(method);

    return (
        <div className="grid gap-1 px-4 py-3.5 text-sm transition-colors hover:bg-text/[0.02]">
            <label className="flex cursor-pointer items-center gap-3">
                <Checkbox
                    checked={chosen && available}
                    disabled={disabled || !available || last}
                    onCheckedChange={(checked) => onChange(checked)}
                />
                <span className="font-medium text-text">{t(`signInMethod_${method}`)}</span>
            </label>
            <p className="ps-7 text-sm font-normal text-text-muted">
                {!available && method === 'google' ? (
                    t('signInNeedsGoogle')
                ) : !available && method === 'code' ? (
                    <Link className="underline" href="/admin/mail">
                        {t('signInNeedsMail')}
                    </Link>
                ) : last ? (
                    t('signInLast')
                ) : (
                    t(`signInMethodHelp_${method}`)
                )}
            </p>
        </div>
    );
}
