import { Captions, CaptionsOff, Keyboard, Mic, MicOff, PhoneOff, RotateCcw, type LucideIcon } from 'lucide-react';
import type { CSSProperties, ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { cn } from '@/lib/cn';

import { AssistantAvatar, type AssistantAvatarStyle } from '../AssistantAvatar';
import type { CallLine } from '../types';
import { CallCaptions } from './CallCaptions';
import { CallClock } from './CallClock';

export type CallState = 'connecting' | 'listening' | 'thinking' | 'speaking' | 'reconnecting' | 'saving';
/** Why there is no call, or no longer one. */
export type CallProblem = 'microphone' | 'unreachable' | 'connection' | 'limit' | 'off';

type Props = {
    dir: 'rtl' | 'ltr';
    assistantName?: string | null | undefined;
    /** False where the name stands above the call already. */
    titled?: boolean | undefined;
    assistantAvatar?: AssistantAvatarStyle | undefined;
    /** The record the chat is about. */
    about?: string | null | undefined;
    state: CallState;
    problem?: CallProblem | null | undefined;
    seconds: number;
    /** How loud the one talking is, 0 to 1. */
    level?: number;
    muted: boolean;
    captions: boolean;
    /** What was said, oldest first. */
    lines: CallLine[];
    /** What the Assistant looked up. */
    activity?: ReactNode;
    /** The proposal waiting for a decision. */
    children?: ReactNode;
    onInterrupt: () => void;
    onCaptions: (shown: boolean) => void;
    onMute: (muted: boolean) => void;
    onType: () => void;
    onEnd: () => void;
    onRetry: () => void;
};

const RETRIED: CallProblem[] = ['microphone', 'unreachable', 'connection'];

/** ASST-C02..C04: a voice call, in the place of the chat it belongs to. */
export function VoiceCallScreen({
    dir,
    assistantName,
    titled = true,
    assistantAvatar = 'classic',
    about,
    state,
    problem,
    seconds,
    level = 0,
    muted,
    captions,
    lines,
    activity,
    children,
    onInterrupt,
    onCaptions,
    onMute,
    onType,
    onEnd,
    onRetry,
}: Props) {
    const t = useTranslations('assistant');

    if (problem) {
        return (
            <section
                aria-label={t('callTitle')}
                className="flex min-h-0 flex-1 flex-col items-center justify-center gap-6 px-6 pt-[env(safe-area-inset-top)] pb-[max(24px,env(safe-area-inset-bottom))] text-center"
            >
                <span className="grid size-20 place-items-center rounded-full bg-text/[0.06] text-text-muted">
                    {problem === 'microphone' ? (
                        <MicOff className="size-8" strokeWidth={1.5} aria-hidden={true} />
                    ) : (
                        <PhoneOff className="size-8" strokeWidth={1.5} aria-hidden={true} />
                    )}
                </span>
                <div role="alert" className="max-w-sm">
                    <h2 className="text-xl font-semibold">{t(`callProblem_${problem}`)}</h2>
                    <p className="mt-2 text-text-muted">{t(`callProblemHelp_${problem}`)}</p>
                </div>
                <div className="grid w-full max-w-sm gap-2.5">
                    <Button type="button" className="h-12 rounded-2xl text-base" onClick={onType}>
                        <Keyboard aria-hidden={true} />
                        {t('callContinueInText')}
                    </Button>
                    {RETRIED.includes(problem) && (
                        <Button
                            type="button"
                            variant="outline"
                            className="h-12 rounded-2xl text-base"
                            onClick={onRetry}
                        >
                            <RotateCcw aria-hidden={true} />
                            {t('retry')}
                        </Button>
                    )}
                </div>
            </section>
        );
    }

    const live = state !== 'connecting' && state !== 'reconnecting' && state !== 'saving';
    const speaking = state === 'speaking';
    const interrupt = t(muted ? 'callInterruptTap' : 'callInterrupt');
    const name = assistantName || t('title');
    const reading = captions && lines.length > 0;

    return (
        <section
            aria-label={t('callTitle')}
            data-call-state={state}
            className="call-screen flex min-h-0 flex-1 flex-col"
            style={{ '--level': live && !(muted && state === 'listening') ? level : 0 } as CSSProperties}
        >
            <header className="grid shrink-0 grid-cols-[1fr_minmax(0,auto)_1fr] items-center gap-2 px-4 pt-[calc(env(safe-area-inset-top,0px)+0.5rem)]">
                <button
                    type="button"
                    aria-label={t('callCaptions')}
                    aria-pressed={captions}
                    title={t('callCaptions')}
                    onClick={() => onCaptions(!captions)}
                    className={cn(
                        'press-wash grid size-11 cursor-pointer place-items-center rounded-full border outline-none focus-visible:ring-2 focus-visible:ring-accent',
                        captions
                            ? 'border-accent/40 bg-accent/15 text-accent'
                            : 'border-border/60 bg-text/[0.05] text-text-muted',
                    )}
                >
                    {captions ? (
                        <Captions className="size-5" aria-hidden={true} />
                    ) : (
                        <CaptionsOff className="size-5" aria-hidden={true} />
                    )}
                </button>
                <div className="min-w-0 text-center">
                    <h2 className={cn('truncate text-base font-semibold', !titled && 'sr-only')}>{name}</h2>
                    {about && (
                        <p dir="auto" className="truncate text-xs text-text-muted">
                            {about}
                        </p>
                    )}
                </div>
                <CallClock
                    seconds={seconds}
                    className="justify-self-end rounded-full border border-border/60 bg-text/[0.05] px-3 py-1 text-sm"
                />
            </header>

            <div
                className={cn(
                    'flex w-full flex-col items-center px-5',
                    reading || children
                        ? 'shrink-0 gap-2 pt-2'
                        : 'min-h-0 flex-1 justify-center gap-5 overflow-y-auto py-4',
                )}
            >
                <button
                    type="button"
                    disabled={!speaking}
                    aria-label={interrupt}
                    onClick={onInterrupt}
                    className={cn(
                        'call-face grid shrink-0 place-items-center rounded-full outline-none focus-visible:ring-2 focus-visible:ring-accent enabled:cursor-pointer',
                        'transition-[width,height,margin] duration-300 ease-out motion-reduce:transition-none',
                        children
                            ? 'my-4 size-16 [--ring:0.375rem]'
                            : reading
                              ? 'my-6 size-26 [--ring:0.5rem] [@media(max-height:44rem)]:my-4 [@media(max-height:44rem)]:size-16 [@media(max-height:44rem)]:[--ring:0.375rem]'
                              : 'my-12 size-40',
                    )}
                >
                    <AssistantAvatar
                        variant={assistantAvatar}
                        size="lg"
                        className={cn(
                            'transition-[width,height] duration-300 ease-out motion-reduce:transition-none',
                            children ? 'size-14' : reading ? 'size-23 [@media(max-height:44rem)]:size-14' : 'size-36',
                        )}
                        searching={state === 'thinking'}
                        alive={live}
                    />
                </button>

                <div className="grid justify-items-center gap-1 text-center">
                    <p
                        role="status"
                        className="flex items-center gap-2 rounded-full bg-text/[0.06] px-4 py-1.5 text-sm font-medium"
                    >
                        {muted && state === 'listening' ? (
                            <>
                                <MicOff className="size-4 text-status-warn-ink" aria-hidden={true} />
                                {t('callMuted')}
                            </>
                        ) : (
                            <>
                                <span
                                    className={cn('size-2 rounded-full', live ? 'bg-accent' : 'bg-status-warn')}
                                    aria-hidden={true}
                                />
                                {t(`callState_${state}`)}
                            </>
                        )}
                    </p>
                    {(speaking || !children) && (
                        <p className={cn('text-xs text-text-muted', !speaking && 'invisible')}>{interrupt}</p>
                    )}
                </div>

                {!reading && !children && activity}
            </div>

            {(reading || children) && (
                <CallCaptions
                    dir={dir}
                    name={name}
                    lines={captions ? (children ? lines.slice(-1) : lines) : []}
                    answering={speaking || state === 'thinking'}
                    speaking={speaking}
                    deciding={Boolean(children)}
                >
                    {activity}
                    {children}
                </CallCaptions>
            )}

            <div className="mx-auto grid w-full max-w-sm shrink-0 grid-cols-3 px-5 pt-3 pb-[max(20px,env(safe-area-inset-bottom))]">
                <Control
                    icon={muted ? MicOff : Mic}
                    label={t(muted ? 'callUnmute' : 'callMute')}
                    tone={muted ? 'on' : 'plain'}
                    onClick={() => onMute(!muted)}
                />
                <Control icon={Keyboard} label={t('callType')} onClick={onType} />
                <Control icon={PhoneOff} label={t('callEnd')} tone="danger" onClick={onEnd} />
            </div>
        </section>
    );
}

const tones = {
    plain: 'bg-text/[0.08] text-text hover:bg-text/[0.12]',
    on: 'bg-text text-bg',
    danger: 'bg-[#dc2626] text-white hover:bg-[#b91c1c]',
} as const;

function Control({
    icon: Icon,
    label,
    tone = 'plain',
    onClick,
}: {
    icon: LucideIcon;
    label: string;
    tone?: keyof typeof tones;
    onClick: () => void;
}) {
    return (
        <button
            type="button"
            onClick={onClick}
            className="group grid cursor-pointer justify-items-center gap-1.5 text-sm outline-none"
        >
            <span
                className={cn(
                    'press-wash grid size-15 place-items-center rounded-full transition-colors group-focus-visible:ring-2 group-focus-visible:ring-accent group-focus-visible:ring-offset-2 group-focus-visible:ring-offset-bg',
                    tones[tone],
                )}
            >
                <Icon className="size-6" strokeWidth={1.75} aria-hidden={true} />
            </span>
            {label}
        </button>
    );
}
