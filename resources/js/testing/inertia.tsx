import { useState, type AnchorHTMLAttributes, type FormEvent, type ReactNode } from 'react';
import { vi } from 'vite-plus/test';

type Data = Record<string, unknown>;

/** What the fake server answers the next form post with: nothing, or a refusal. */
export const server = { errors: {} as Record<string, string>, flash: {} as Data };

/** Every post a form made: where to, and the data after its transform. */
export const posted = vi.fn<(action: string, data: Data) => void>();

type Props = {
    action: string;
    transform?: (data: Data) => Data;
    onBefore?: (visit: { data: Data }) => boolean | void;
    onStart?: () => void;
    onFlash?: (flash: Data) => void;
    onSuccess?: (page: { flash: Data }) => void;
    onError?: () => void;
    onInput?: (event: FormEvent<HTMLFormElement>) => void;
    children: ReactNode | ((slot: { errors: Record<string, string>; processing: boolean }) => ReactNode);
    className?: string;
};

// Stands in for Inertia's `<Form>` in component tests: it collects the named fields the way the
// real one does, runs the same callbacks, and answers from `server` instead of the network.
export function Form({
    action,
    transform,
    onBefore,
    onStart,
    onFlash,
    onSuccess,
    onError,
    onInput,
    children,
    className,
}: Props) {
    const [errors, setErrors] = useState<Record<string, string>>({});

    function submit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();

        // The button that was pressed goes along when it has a name, as the real form sends it.
        const { submitter } = event.nativeEvent as SubmitEvent;
        const fields = Object.fromEntries(new FormData(event.currentTarget, submitter));
        const data = transform ? transform(fields) : fields;

        if (onBefore?.({ data }) === false) {
            return;
        }

        onStart?.();
        posted(action, data);
        setErrors(server.errors);

        if (Object.keys(server.errors).length > 0) {
            onFlash?.(server.flash);
            onError?.();
        } else {
            onSuccess?.({ flash: server.flash });
        }
    }

    return (
        <form className={className} onInput={onInput} onSubmit={submit}>
            {typeof children === 'function' ? children({ errors, processing: false }) : children}
        </form>
    );
}

/** Stands in for Inertia's `<Link>`: a plain link, so a test reads where it goes. */
export function Link(props: AnchorHTMLAttributes<HTMLAnchorElement>) {
    return <a {...props} />;
}

/** The page as a component sees it: the test's own address, and no shared props. */
export function usePage() {
    return { url: `${window.location.pathname}${window.location.search}`, props: {} };
}
