import { Toast as ToastPrimitive } from '@base-ui/react/toast';
import { CircleCheck, Undo2, X } from 'lucide-react';
import { useEffect, useRef, type ReactNode } from 'react';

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

// Completion receipts expire even if the browser loses focus. Keep the remaining
// Undo time while the reader is interacting with the stack.
function CompletionIcon({ id, paused }: { id: string; paused: boolean }) {
    const { close } = ToastPrimitive.useToastManager();
    const remaining = useRef(TOAST_TIMEOUT);
    useEffect(() => {
        if (paused) return;
        const start = Date.now();
        const timer = window.setTimeout(() => close(id), remaining.current);
        return () => {
            window.clearTimeout(timer);
            remaining.current = Math.max(0, remaining.current - (Date.now() - start));
        };
    }, [close, id, paused]);

    return <CircleCheck aria-hidden className="size-5 shrink-0 text-success" />;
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
                render={(props, { expanded }) => (
                    <div {...props}>
                        {toast.type === 'completion' && (
                            <CompletionIcon id={toast.id} paused={expanded || Boolean(toast.actionProps?.disabled)} />
                        )}
                        {props.children}
                    </div>
                )}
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
    completion?: boolean;
    labels: { undo: string; failed: string };
    /** The module's real restore. The toast only needs to know whether it landed. */
    undo: () => Promise<void>;
    /** Called once when the toast closes without Undo being clicked (e.g. timeout or swipe). */
    onCommit?: () => void;
};

// Ported from Enan's useUndoToast: the receipt for a reversible action. Undo is inert while the
// restore is in flight, and a restore that fails says so and stays until dismissed.
export function useUndoToast() {
    const manager = ToastPrimitive.useToastManager();

    return ({ message, labels, undo, completion, onCommit }: UndoToast) => {
        let undone = false;
        let committed = false;
        const action = (
            <>
                <Undo2 aria-hidden className="size-4 rtl:-scale-x-100" />
                {labels.undo}
            </>
        );
        const id = manager.add({
            title: message,
            ...(completion && { type: 'completion', timeout: 0 }),
            onClose: () => {
                if (!undone && !committed) {
                    committed = true;
                    onCommit?.();
                }
            },
            actionProps: {
                children: action,
                onClick: () => {
                    undone = true;
                    manager.update(id, { timeout: 0, actionProps: { children: action, disabled: true } });
                    void undo().then(
                        () => manager.close(id),
                        () =>
                            manager.update(id, {
                                title: labels.failed,
                                type: 'error',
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
