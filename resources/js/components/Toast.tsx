import { Toast as ToastPrimitive } from '@base-ui/react/toast';
import { Undo2, X } from 'lucide-react';
import type { ReactNode } from 'react';

import { Button } from './Button';

// Eight seconds is long enough to read one sentence and reach the action beside it (EP-B36a). The
// primitive holds the timer while the viewport is hovered or focused, and Trash is the way back
// that outlives it.
const TOAST_TIMEOUT = 8000;
// Three at once, each undoable on its own: a newer action never takes an older one's Undo away.
const TOAST_LIMIT = 3;

const touch = 'pointer-coarse:min-h-11 pointer-coarse:min-w-11';

type HostProps = { children: ReactNode; label: string; closeLabel: string };

// Ported from Enan's ToastHost: the app's one place for receipts. One row and one way out: the
// action when the toast carries one, a dismiss when it does not.
export function ToastHost({ children, label, closeLabel }: HostProps) {
    return (
        <ToastPrimitive.Provider timeout={TOAST_TIMEOUT} limit={TOAST_LIMIT}>
            {children}
            <ToastPrimitive.Portal>
                <ToastPrimitive.Viewport data-slot="toast-viewport" aria-label={label} className="outline-none">
                    <ToastList closeLabel={closeLabel} />
                </ToastPrimitive.Viewport>
            </ToastPrimitive.Portal>
        </ToastPrimitive.Provider>
    );
}

function ToastList({ closeLabel }: { closeLabel: string }) {
    const { toasts } = ToastPrimitive.useToastManager();

    return toasts.map((toast) => (
        // Down only: a sideways swipe would need mirroring for Arabic.
        <ToastPrimitive.Root
            key={toast.id}
            toast={toast}
            data-slot="toast"
            swipeDirection={['down']}
            className="rounded-xl outline-none"
        >
            <ToastPrimitive.Content
                data-slot="toast-content"
                className="flex items-center gap-3 overflow-hidden p-2 ps-4"
            >
                <span className="grid min-w-0 flex-1 gap-1 py-1.5">
                    <ToastPrimitive.Title data-slot="toast-title" className="min-w-0 flex-1 text-balance" />
                </span>
                <span className="ms-auto flex items-center gap-3">
                    {toast.actionProps?.children ? (
                        <ToastPrimitive.Action
                            data-slot="toast-action"
                            render={<Button variant="ghost" className={touch} />}
                        />
                    ) : (
                        <ToastPrimitive.Close
                            data-slot="toast-close"
                            aria-label={closeLabel}
                            render={<Button variant="ghost" size="icon-sm" className={touch} />}
                        >
                            <X aria-hidden={true} />
                        </ToastPrimitive.Close>
                    )}
                </span>
            </ToastPrimitive.Content>
        </ToastPrimitive.Root>
    ));
}

type UndoToast = {
    /** The sentence the toast reads. It names the kind of record, not its title. */
    message: string;
    labels: { undo: string; failed: string };
    /** The module's real restore. The toast only needs to know whether it landed. */
    undo: () => Promise<void>;
};

// Ported from Enan's useUndoToast: the receipt for a reversible action. Undo is inert while the
// restore is in flight, and a restore that fails says so and stays until dismissed.
export function useUndoToast() {
    const manager = ToastPrimitive.useToastManager();

    return ({ message, labels, undo }: UndoToast) => {
        const action = (
            <>
                <Undo2 aria-hidden className="size-4 rtl:-scale-x-100" />
                {labels.undo}
            </>
        );
        const id = manager.add({
            title: message,
            actionProps: {
                children: action,
                onClick: () => {
                    manager.update(id, { timeout: 0, actionProps: { children: action, disabled: true } });
                    void undo().then(
                        () => manager.close(id),
                        () =>
                            manager.update(id, {
                                title: labels.failed,
                                priority: 'high',
                                timeout: 0,
                                actionProps: { children: undefined },
                            }),
                    );
                },
            },
        });
    };
}

/** A sentence the reader should not miss, such as an action that was refused. */
export function useNotice() {
    const manager = ToastPrimitive.useToastManager();

    return (message: string) => void manager.add({ title: message, priority: 'high' });
}
