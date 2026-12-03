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
        <form
            ref={form}
            className="grid gap-5"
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
    );
}
