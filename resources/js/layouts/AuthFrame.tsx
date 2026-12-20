import { Link, router, usePage } from '@inertiajs/react';
import { ShieldCheck } from 'lucide-react';
import { useEffect, useState, type ReactNode } from 'react';
import { IntlProvider, useTranslations } from 'use-intl';

import { LanguageToggle } from '@/components/LanguageToggle';
import { Logo } from '@/components/Logo';
import { forgetReturnNames } from '@/entity/adapter/useReturnTo';
import { intlLocale } from '@/lib/format';
import { useDocumentLanguage } from '@/lib/useDocumentLanguage';
import { useLanguageChoice } from '@/lib/useLanguageChoice';
import { useTokenExpired } from '@/lib/useTokenExpired';
import type { SharedProps } from '@/types/shared';

// Ported from Enan's AuthFrame: the sign-in pages sit on the canvas, with a
// solid panel and the product's mark above it. The language toggle keeps the top corner, so the
// language is chosen the same way before and after signing in.
export function AuthFrame({ children }: { children: ReactNode }) {
    const { locale, dir, messages, numerals } = usePage<SharedProps>().props;
    useDocumentLanguage(locale, dir);
    // EP-B57: whoever signs in next in this tab sees none of the record names the last one saw.
    useEffect(forgetReturnNames, []);

    return (
        <IntlProvider locale={intlLocale(locale, numerals)} messages={messages} timeZone="UTC">
            <Frame>{children}</Frame>
        </IntlProvider>
    );
}

function Frame({ children }: { children: ReactNode }) {
    const t = useTranslations('auth');
    const common = useTranslations('common');
    const errors = useTranslations('errors');
    const { locale } = usePage<SharedProps>().props;
    const { pending, choose } = useLanguageChoice();
    const [expired, setExpired] = useState(false);

    useTokenExpired(() => setExpired(true));
    useEffect(() => router.on('navigate', () => setExpired(false)), []);

    return (
        <div className="auth-page relative grid min-h-dvh place-items-center px-4 pt-[calc(env(safe-area-inset-top)+5rem)] pb-[calc(env(safe-area-inset-bottom)+2.5rem)] sm:py-16">
            <div className="absolute end-4 top-[calc(env(safe-area-inset-top)+1rem)] sm:end-6 sm:top-[calc(env(safe-area-inset-top)+1.5rem)]">
                <LanguageToggle
                    current={locale}
                    label={common('language')}
                    names={{ en: common('english'), ar: common('arabic') }}
                    pending={pending}
                    onChoose={choose}
                />
            </div>
            <main id="content" className="w-full max-w-[400px]">
                <div className="auth-panel rounded-[20px] border p-6 sm:p-8">
                    <Link
                        href="/login"
                        className="mb-7 flex w-fit items-center gap-3 rounded-lg font-display text-brand outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
                    >
                        <span className="inline-flex size-9 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent ring-1 ring-accent/25 ring-inset">
                            <Logo className="size-[22px]" />
                        </span>
                        <span className="grid">
                            <span className="font-semibold">{common('brand')}</span>
                            <span className="text-xs font-normal text-text-muted">{common('tagline')}</span>
                        </span>
                    </Link>
                    {expired && (
                        <p role="status" className="mb-4 text-sm text-danger">
                            {errors('expired')}
                        </p>
                    )}
                    {children}
                    <p className="mt-6 flex items-center justify-center gap-2 text-center text-xs text-text-muted">
                        <ShieldCheck className="size-4 shrink-0" aria-hidden={true} />
                        {t('secure')}
                    </p>
                </div>
            </main>
        </div>
    );
}
