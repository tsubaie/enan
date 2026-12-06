import { Head, Link } from '@inertiajs/react';
import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Checkbox } from '@/components/Checkbox';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Property, PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { adminLayout } from '@/layouts/AdminLayout';

import { useWrite } from './write';

type Method = 'password' | 'code' | 'google' | 'passkey';
type Status = { chosen: Method[]; available: Record<Method, boolean>; enabled: Method[] };
type Props = { methods: Status; google: string | null; google_redirect: string };

const offered: Method[] = ['password', 'code', 'google', 'passkey'];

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
            <div className="max-w-3xl">
                <RecordSection title={t('signInMethods')}>
                    <p className="px-1 text-xs leading-relaxed text-text-muted">{t('signInMethodsHelp')}</p>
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
                {/* ADMIN-B65: the Google client is the server's own; this page says whether one is set and where Google must send people back. */}
                <RecordSection title={t('googleClient')}>
                    <p className="px-1 text-xs leading-relaxed text-text-muted">
                        {google ? t('googleFromEnv') : t('googleHelp')}
                    </p>
                    <PropertySheet>
                        <Property label={t('googleRedirect')} quiet>
                            <code
                                dir="ltr"
                                className="inline-block rounded-lg bg-text/[0.06] px-2 py-1 font-mono text-xs break-all"
                            >
                                {google_redirect}
                            </code>
                        </Property>
                        {google && (
                            <Property label={t('googleClientId')} quiet>
                                <code
                                    dir="ltr"
                                    className="inline-block rounded-lg bg-text/[0.06] px-2 py-1 font-mono text-xs break-all"
                                >
                                    {google}
                                </code>
                            </Property>
                        )}
                    </PropertySheet>
                </RecordSection>
            </div>
        </>
    );
}

SignIn.layout = adminLayout;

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
            <p className="ps-7 text-xs font-light text-text-muted">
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
