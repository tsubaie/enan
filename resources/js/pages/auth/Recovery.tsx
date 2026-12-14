import { Form, Head } from '@inertiajs/react';
import { ArrowRight } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { AuthFrame } from '@/layouts/AuthFrame';

// ADMIN-B02, ported from Enan's recovery form: the operator's token, the administrator it is for,
// and their new password. The token works once.
export default function Recovery() {
    const t = useTranslations('auth');
    const errors = useTranslations('errors');
    const refusal = (failed: Record<string, string>) =>
        failed.token === 'rate_limited'
            ? errors('rate_limited')
            : failed.token === 'not_found'
              ? errors('not_found')
              : failed.token
                ? errors('forbidden')
                : Object.keys(failed).length > 0
                  ? errors('validation_failed')
                  : null;

    return (
        <>
            <Head title={t('recoveryTitle')} />
            <div className="mb-6">
                <h1 className="text-2xl leading-relaxed font-semibold ltr:tracking-tight">{t('recoveryTitle')}</h1>
                <p className="mt-2 text-sm text-text-muted">{t('recoveryDescription')}</p>
            </div>
            <Form
                action="/recovery"
                method="post"
                className="grid gap-5"
                options={{ preserveScroll: true }}
                resetOnError={['password']}
            >
                {({ errors: failed, processing }) => (
                    <>
                        <Field label={t('recoveryToken')}>
                            {(control) => <Input name="token" dir="ltr" autoComplete="off" required {...control} />}
                        </Field>
                        <Field label={t('email')}>
                            {(control) => (
                                <Input name="email" type="email" autoComplete="username" required {...control} />
                            )}
                        </Field>
                        <Field label={t('password')}>
                            {(control) => (
                                <>
                                    <Input
                                        name="password"
                                        type="password"
                                        autoComplete="new-password"
                                        required
                                        minLength={12}
                                        {...control}
                                    />
                                    <span className="text-xs text-text-muted">{t('passwordHelp')}</span>
                                </>
                            )}
                        </Field>
                        {refusal(failed) && <ErrorPanel>{refusal(failed)}</ErrorPanel>}
                        <Button type="submit" disabled={processing}>
                            {t('recovery')}
                            <ArrowRight className="rtl:rotate-180" aria-hidden={true} />
                        </Button>
                    </>
                )}
            </Form>
        </>
    );
}

Recovery.layout = (page: ReactNode) => <AuthFrame>{page}</AuthFrame>;
