import { Form } from '@inertiajs/react';
import { X } from 'lucide-react';
import { useEffect, useRef, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';

import { markListStale } from './stale-list';

type Props = {
    title: string;
    /** Where the new record is posted. The server redirects to the list with the record open. */
    action: string;
    cancel: () => void;
    /** The module's fields, each named for the server, given the server's error code per field. */
    children: (errors: Partial<Record<string, string>>) => ReactNode;
};

// EP-B21: the create surface every module shares: a heading, the module's fields, Create and
// Cancel. It is Inertia's own form, so the fields travel by name. The visit replaces the form's
// history entry, so closing the new record goes back to the list, whose rows are then fetched again.
export function EntityCreateForm({ title, action, cancel, children }: Props) {
    const t = useTranslations('common');
    const heading = useRef<HTMLHeadingElement>(null);

    // A create form is opened to type into, so focus goes to its first field.
    useEffect(() => {
        heading.current
            ?.closest('form')
            ?.querySelector<HTMLElement>('input:not([type="hidden"]), textarea, select')
            ?.focus({ preventScroll: true });
    }, []);

    return (
        <>
            <CreateSheetBar close={cancel} label={t('close')} />
            <Form
                action={action}
                method="post"
                className="grid gap-6 p-4 lg:px-8 lg:pt-7 lg:pb-5"
                options={{ replace: true, preserveScroll: true }}
                onSuccess={markListStale}
            >
                {({ errors, processing }) => (
                    <>
                        <h2
                            ref={heading}
                            tabIndex={-1}
                            className="px-2 text-xs font-medium text-text-muted outline-none"
                        >
                            {title}
                        </h2>
                        {children(errors)}
                        <div className="flex gap-2 px-2">
                            <Button type="submit" disabled={processing}>
                                {t('create')}
                            </Button>
                            <Button variant="ghost" onClick={cancel}>
                                {t('cancel')}
                            </Button>
                        </div>
                    </>
                )}
            </Form>
        </>
    );
}

// Ported from Enan's CreateSheetBar. Below 1024 px the form opens in the same sheet as a record,
// so it carries the same top: the handle and the round close. From 1024 px the form's own Cancel
// is the way out, and the form is not a record, so it has no record bar.
function CreateSheetBar({ close, label }: { close: () => void; label: string }) {
    return (
        <div className="panel-bar sticky top-0 z-20 flex min-h-12 items-center px-3 pt-4 pb-2 lg:hidden">
            <span
                aria-hidden={true}
                className="absolute inset-x-0 top-1.5 mx-auto h-1 w-9 rounded-full bg-text-muted/40"
            />
            <Button
                variant="ghost"
                size="icon-sm"
                aria-label={label}
                onClick={close}
                className="ms-auto size-9 rounded-full bg-surface-raised"
            >
                <X className="size-4" />
            </Button>
        </div>
    );
}
