import { X } from 'lucide-react';
import { useEffect, useRef, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';

type Props = {
    title: string;
    pending: boolean;
    cancel: () => void;
    onSubmit: (fields: FormData) => void;
    children: ReactNode;
};

// EP-B21: the create surface every module shares: a heading, the module's fields, Create and Cancel.
export function EntityCreateForm({ title, pending, cancel, onSubmit, children }: Props) {
    const t = useTranslations('common');
    const form = useRef<HTMLFormElement>(null);

    // A create form is opened to type into, so focus goes to its first field.
    useEffect(() => {
        form.current?.querySelector<HTMLElement>('input, textarea, select')?.focus({ preventScroll: true });
    }, []);

    return (
        <>
            <CreateSheetBar close={cancel} label={t('close')} />
            <form
                ref={form}
                className="grid gap-5 p-5"
                onSubmit={(event) => {
                    event.preventDefault();
                    onSubmit(new FormData(event.currentTarget));
                }}
            >
                <h2 tabIndex={-1} className="text-xl font-semibold outline-none">
                    {title}
                </h2>
                {children}
                <div className="flex gap-2">
                    <Button type="submit" disabled={pending}>
                        {t('create')}
                    </Button>
                    <Button variant="outline" onClick={cancel}>
                        {t('cancel')}
                    </Button>
                </div>
            </form>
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
