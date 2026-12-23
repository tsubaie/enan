import { router } from '@inertiajs/react';
import { createContext, use, useCallback, useMemo, useRef, useState, type ReactNode } from 'react';

import { VoiceCaptureSheet } from '@/components/voice/VoiceCaptureSheet';

type VoiceCaptureApi = {
    enabled: boolean;
    open: () => void;
    close: () => void;
};

const VoiceCaptureContext = createContext<VoiceCaptureApi | null>(null);

export function useVoiceCapture() {
    return use(VoiceCaptureContext);
}

export function VoiceCaptureProvider({
    enabled,
    userKey,
    children,
}: {
    enabled: boolean;
    userKey: string | null;
    children: ReactNode;
}) {
    const [open, setOpen] = useState(false);
    const openerRef = useRef<HTMLElement | null>(null);

    const handleOpen = useCallback(() => {
        if (!enabled) {
            return;
        }
        openerRef.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
        setOpen(true);
    }, [enabled]);

    const handleOpenChange = useCallback((nextOpen: boolean) => {
        setOpen(nextOpen);
        if (!nextOpen) {
            const target = openerRef.current;
            openerRef.current = null;
            if (target && target.isConnected) {
                window.setTimeout(() => target.focus(), 0);
            }
        }
    }, []);

    const handleClose = useCallback(() => handleOpenChange(false), [handleOpenChange]);

    const handleOpenInbox = useCallback(
        (captureId?: string) => {
            handleClose();
            router.visit(captureId ? `/voice?capture=${captureId}` : '/voice');
        },
        [handleClose],
    );

    const value = useMemo<VoiceCaptureApi>(
        () => ({ enabled, open: handleOpen, close: handleClose }),
        [enabled, handleOpen, handleClose],
    );

    return (
        <VoiceCaptureContext value={value}>
            {children}
            {enabled && (
                <VoiceCaptureSheet
                    open={open}
                    onOpenChange={handleOpenChange}
                    userKey={userKey}
                    onOpenInbox={handleOpenInbox}
                />
            )}
        </VoiceCaptureContext>
    );
}
