import { router } from '@inertiajs/react';
import { Mic } from 'lucide-react';
import { createContext, use, useCallback, useMemo, useRef, useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { VoiceCaptureSheet } from '@/components/voice/VoiceCaptureSheet';
import type { VoiceCaptureMode, VoiceCaptureTarget } from '@/lib/voice-drafts';

export type VoiceOpenOptions = {
    target?: VoiceCaptureTarget | null;
    defaultMode?: VoiceCaptureMode;
    onInsertTranscript?: (transcript: string) => void;
};

type VoiceCaptureApi = {
    enabled: boolean;
    open: (options?: VoiceOpenOptions) => void;
    close: () => void;
};

const VoiceCaptureContext = createContext<VoiceCaptureApi | null>(null);

export function useVoiceCapture() {
    return use(VoiceCaptureContext);
}

/** Contextual Dictate trigger for open Notes and Committees; renders nothing when AI voice is off. */
export function DictateButton({
    target,
    defaultMode = 'auto',
    onInsertTranscript,
    variant = 'ghost',
    className,
}: {
    target: VoiceCaptureTarget;
    defaultMode?: VoiceCaptureMode;
    onInsertTranscript?: (transcript: string) => void;
    variant?: 'ghost' | 'outline';
    className?: string;
}) {
    const voice = useVoiceCapture();
    if (!voice?.enabled) {
        return null;
    }
    return (
        <DictateButtonInner
            onClick={() => voice.open({ target, defaultMode, onInsertTranscript })}
            variant={variant}
            className={className}
        />
    );
}

function DictateButtonInner({
    onClick,
    variant,
    className,
}: {
    onClick: () => void;
    variant: 'ghost' | 'outline';
    className?: string;
}) {
    const t = useTranslations('voice');

    return (
        <Button type="button" variant={variant} size="sm" className={className} onClick={onClick}>
            <Mic className="size-3.5 text-accent" aria-hidden={true} />
            {t('dictate')}
        </Button>
    );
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
    const [initialTarget, setInitialTarget] = useState<VoiceCaptureTarget | null>(null);
    const [initialMode, setInitialMode] = useState<VoiceCaptureMode | undefined>(undefined);
    const [hasInsertCallback, setHasInsertCallback] = useState(false);
    const onInsertRef = useRef<((transcript: string) => void) | null>(null);
    const openerRef = useRef<HTMLElement | null>(null);

    const handleOpen = useCallback(
        (options?: VoiceOpenOptions) => {
            if (!enabled) {
                return;
            }
            openerRef.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
            setInitialTarget(options?.target ?? null);
            setInitialMode(options?.defaultMode);
            onInsertRef.current = options?.onInsertTranscript ?? null;
            setHasInsertCallback(Boolean(options?.onInsertTranscript));
            setOpen(true);
        },
        [enabled],
    );

    const handleOpenChange = useCallback((nextOpen: boolean) => {
        setOpen(nextOpen);
        if (!nextOpen) {
            setInitialTarget(null);
            setInitialMode(undefined);
            onInsertRef.current = null;
            setHasInsertCallback(false);
            const target = openerRef.current;
            openerRef.current = null;
            if (target && target.isConnected) {
                window.setTimeout(() => target.focus(), 0);
            }
        }
    }, []);

    const handleInsertTranscript = useCallback(
        (transcript: string) => {
            const callback = onInsertRef.current;
            handleOpenChange(false);
            callback?.(transcript);
        },
        [handleOpenChange],
    );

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
                    initialTarget={initialTarget}
                    initialMode={initialMode}
                    onInsertTranscript={hasInsertCallback ? handleInsertTranscript : undefined}
                    onOpenInbox={handleOpenInbox}
                />
            )}
        </VoiceCaptureContext>
    );
}
