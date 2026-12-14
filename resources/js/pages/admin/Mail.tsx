import { Form, Head, usePage } from '@inertiajs/react';
import { CircleCheck, CircleDashed } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { Property, PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { adminLayout } from '@/layouts/AdminLayout';
import { cn } from '@/lib/cn';

import { useWrite } from './write';

type Status = {
    source: 'saved' | 'environment' | 'none';
    host: string | null;
    port: number | null;
    username: string | null;
    from_address: string | null;
    has_password: boolean;
};

const sourceKey = { saved: 'mailSaved', environment: 'mailFromServer', none: 'mailNotSetUp' } as const;
const reasons = ['auth', 'network', 'tls', 'rejected', 'credentials', 'server', 'not_configured'] as const;

// ADMIN-B60 and ADMIN-B61, ported from Enan's MailPage: whether mail is set up and from where, a
// test message to the administrator's own address, and the server's settings.
export default function Mail({ mail }: { mail: Status }) {
    const t = useTranslations('admin');

    return (
        <>
            <Head title={t('mail')} />
            <div className="w-full">
                <MailState status={mail} />
                <MailServerForm key={JSON.stringify(mail)} status={mail} />
            </div>
        </>
    );
}

Mail.layout = adminLayout;

function MailState({ status }: { status: Status }) {
    const t = useTranslations('admin');
    const errors = useTranslations('errors');
    const flash = usePage().flash as { mail_test_sent?: unknown };
    const { send, pending, errors: failed } = useWrite();
    const ready = status.source !== 'none';
    const Icon = ready ? CircleCheck : CircleDashed;
    const reason = reasons.find((one) => one === failed.mail);

    return (
        <RecordSection title={t('mailStatus')}>
            <PropertySheet>
                <Property label={t('mailStatusLabel')}>
                    <span className="flex min-w-0 items-center gap-3">
                        <span
                            className={cn(
                                'inline-flex items-center gap-1.5 text-sm',
                                ready ? 'text-success' : 'text-text-muted',
                            )}
                        >
                            <Icon className="size-4" aria-hidden={true} />
                            {t(sourceKey[status.source])}
                        </span>
                        <Button
                            variant="outline"
                            size="sm"
                            className="ms-auto h-7 rounded-full px-3 text-xs"
                            disabled={!ready || pending}
                            onClick={() => send({ url: '/admin/mail/test', method: 'post' })}
                        >
                            {pending ? t('mailSending') : t('mailSendTest')}
                        </Button>
                    </span>
                </Property>
            </PropertySheet>
            {typeof flash.mail_test_sent === 'string' && !failed.mail && (
                <p role="status" className="px-1 text-nav font-normal text-success">
                    {t('mailTestSent', { to: flash.mail_test_sent })}
                </p>
            )}
            {failed.mail &&
                (reason ? (
                    <p role="alert" className="px-1 text-nav font-normal text-danger">
                        {t(`mailError_${reason}`)}
                    </p>
                ) : (
                    <ErrorPanel>{errors('mail_failed')}</ErrorPanel>
                ))}
        </RecordSection>
    );
}

function MailServerForm({ status }: { status: Status }) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const remove = useWrite();
    const hint = (text: string) => <span className="text-sm font-normal text-text-muted">{text}</span>;

    return (
        <RecordSection title={t('mailServer')}>
            <p className="px-1 text-sm leading-relaxed text-text-muted">
                {status.source === 'environment' ? t('mailServerFromEnv') : t('mailServerHelp')}
            </p>
            <Form
                action="/admin/mail"
                method="put"
                className="entity-surface grid gap-4 rounded-2xl border border-border/60 bg-bg/50 p-5"
                options={{ preserveScroll: true }}
                transform={(data) => ({ ...data, port: Number(data.port) })}
            >
                {({ errors: failed, processing, wasSuccessful }) => (
                    <>
                        <div className="grid gap-1.5">
                            <div className="grid items-start gap-4 sm:grid-cols-[minmax(0,1fr)_9rem]">
                                <Field label={t('mailHost')} error={failed.host && t('mailHostInvalid')}>
                                    {(control) => (
                                        <Input
                                            name="host"
                                            dir="ltr"
                                            required
                                            defaultValue={status.host ?? ''}
                                            {...control}
                                        />
                                    )}
                                </Field>
                                <Field label={t('mailPort')} error={failed.port && t('mailPortHint')}>
                                    {(control) => (
                                        <Input
                                            name="port"
                                            dir="ltr"
                                            type="number"
                                            required
                                            defaultValue={status.port ?? 587}
                                            {...control}
                                        />
                                    )}
                                </Field>
                            </div>
                            {hint(t('mailPortHint'))}
                        </div>
                        <div className="grid items-start gap-4 sm:grid-cols-2">
                            <Field label={t('mailUsername')}>
                                {(control) => (
                                    <Input
                                        name="username"
                                        dir="ltr"
                                        autoComplete="off"
                                        defaultValue={status.username ?? ''}
                                        {...control}
                                    />
                                )}
                            </Field>
                            <Field label={t('mailPassword')}>
                                {(control) => (
                                    <>
                                        <Input
                                            name="password"
                                            dir="ltr"
                                            type="password"
                                            autoComplete="new-password"
                                            {...control}
                                        />
                                        {status.has_password && hint(t('mailPasswordKept'))}
                                    </>
                                )}
                            </Field>
                        </div>
                        <Field label={t('mailFrom')} error={failed.from_address && t('mailFromInvalid')}>
                            {(control) => (
                                <Input
                                    name="from_address"
                                    dir="ltr"
                                    type="email"
                                    required
                                    defaultValue={status.from_address ?? ''}
                                    {...control}
                                />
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
                                    onClick={() => remove.send({ url: '/admin/mail', method: 'delete' })}
                                >
                                    {t('mailRemove')}
                                </Button>
                            )}
                            {wasSuccessful && (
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
