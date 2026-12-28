import { Form, Head, Link } from '@inertiajs/react';
import { ArrowRight } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { AuthFrame } from '@/layouts/AuthFrame';

export default function ConfirmPassword() {
    const t = useTranslations('auth');
    const c = useTranslations('common');
    const errors = useTranslations('errors');

    const message = (error: string | undefined) =>
        error === 'rate_limited' ? errors('rate_limited') : error ? t('confirmPasswordWrong') : undefined;

    return (
        <>
            <Head title={t('confirmPasswordTitle')} />
            <div className="mb-6">
                <h1 className="text-2xl leading-relaxed font-semibold ltr:tracking-tight">
                    {t('confirmPasswordTitle')}
                </h1>
                <p className="mt-2 text-sm text-text-muted">{t('confirmPasswordDescription')}</p>
            </div>
            <Form
                action="/confirm-password"
                method="post"
                className="grid gap-5"
                options={{ preserveScroll: true }}
                resetOnError={['password']}
            >
                {({ errors: failed, processing }) => (
                    <>
                        <Field label={t('password')} error={message(failed.password)}>
                            {(control) => (
                                <Input
                                    name="password"
                                    type="password"
                                    autoComplete="current-password"
                                    autoFocus
                                    required
                                    {...control}
                                />
                            )}
                        </Field>
                        <div className="flex items-center justify-between gap-3">
                            <Link
                                href="/account"
                                className="text-sm text-text-muted underline-offset-4 hover:text-text hover:underline"
                            >
                                {c('cancel')}
                            </Link>
                            <Button type="submit" disabled={processing}>
                                {t('confirmPasswordSubmit')}
                                <ArrowRight className="rtl:rotate-180" aria-hidden={true} />
                            </Button>
                        </div>
                    </>
                )}
            </Form>
        </>
    );
}

ConfirmPassword.layout = (page: ReactNode) => <AuthFrame>{page}</AuthFrame>;
