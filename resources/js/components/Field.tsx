import { useId, type ReactNode } from 'react';

// Ported from Enan's Field: the label, the control and its error carry linked ids, so assistive
// technology says which field failed and why. The control is a render prop; the field owns the ids.
export type FieldControl = {
    id: string;
    'aria-errormessage': string | undefined;
    'aria-invalid': true | undefined;
};

type Props = {
    label: string;
    error?: string | undefined;
    children: (control: FieldControl) => ReactNode;
};

export function Field({ label, error, children }: Props) {
    const base = useId();
    const controlId = `${base}-control`;
    const errorId = `${base}-error`;

    return (
        <div className="grid gap-2">
            <label htmlFor={controlId} className="text-sm font-medium">
                {label}
            </label>
            {children({
                id: controlId,
                'aria-errormessage': error ? errorId : undefined,
                'aria-invalid': error ? true : undefined,
            })}
            {error && (
                <span id={errorId} role="alert" className="text-xs text-danger">
                    {error}
                </span>
            )}
        </div>
    );
}
