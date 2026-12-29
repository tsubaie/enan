import { useId } from 'react';

import { cn } from '@/lib/cn';

export const ASSISTANT_FACES = ['classic', 'visor', 'arch', 'bubble'] as const;
export type AssistantAvatarStyle = (typeof ASSISTANT_FACES)[number];

const sizes = { sm: 'size-8', md: 'size-9', lg: 'size-12' } as const;

const INK = '#141a33';
const GLOW = '#a6e6ff';
const heads = {
    classic: ['#f4f6fb', '#c3d3ff'],
    visor: ['#a9c8ff', '#5377c9'],
    arch: ['#a9c8ff', '#5377c9'],
    bubble: ['#a5acff', '#5cc6fb'],
} as const;

/** On a face 120 wide: the eyes' middle, how far each is from the face's, and half their size. */
const eyes = {
    classic: { y: 60, apart: 16, rx: 6.9, ry: 13.8 },
    visor: { y: 56, apart: 17, rx: 7.5, ry: 10 },
    arch: { y: 64, apart: 15, rx: 7, ry: 9.5 },
    bubble: { y: 48, apart: 18, rx: 7.5, ry: 9.5 },
} as const;

const mouths = { classic: null, visor: 'M51 75q9 8 18 0', arch: 'M52 84q8 6 16 0', bubble: 'M48 70q12 10 24 0' };

type Props = {
    variant?: AssistantAvatarStyle | undefined;
    size?: keyof typeof sizes;
    /** Its eyes go from side to side. A bubble shows the dots of someone typing. */
    searching?: boolean;
    /** It blinks now and then, waiting for the reader. */
    alive?: boolean;
    className?: string;
};

/**
 * The Assistant's face, one of the four the mobile app has, drawn from the same shapes (`AssistantFace` there).
 * In a chat only the newest one moves, so a long chat is not full of blinking.
 */
export function AssistantAvatar({
    variant = 'classic',
    size = 'sm',
    searching = false,
    alive = size !== 'sm',
    className,
}: Props) {
    const head = `face${useId().replace(/\W/g, '')}`;
    const { y, apart, rx, ry } = eyes[variant];
    const typing = variant === 'bubble' && searching;
    const glows = variant === 'visor' || variant === 'arch';
    const paint = glows ? GLOW : INK;
    const mouth = mouths[variant];

    return (
        <svg
            viewBox="0 0 120 120"
            aria-hidden={true}
            data-avatar-variant={variant}
            className={cn('assistant-face shrink-0', searching && 'face-searching', sizes[size], className)}
        >
            <defs>
                <linearGradient id={head} x1="0" y1="0" x2="0" y2="1">
                    <stop offset="0" stopColor={heads[variant][0]} />
                    <stop offset="1" stopColor={heads[variant][1]} />
                </linearGradient>
            </defs>
            {variant === 'classic' && (
                <circle
                    cx={60}
                    cy={60}
                    r={59}
                    fill={`url(#${head})`}
                    stroke={INK}
                    strokeOpacity={0.12}
                    strokeWidth={2}
                />
            )}
            {variant === 'visor' && (
                <>
                    <rect x={2} y={46} width={18} height={34} rx={9} fill={heads.visor[1]} />
                    <rect x={100} y={46} width={18} height={34} rx={9} fill={heads.visor[1]} />
                    <rect x={9} y={14} width={102} height={94} rx={42} fill={`url(#${head})`} />
                    <rect x={20} y={31} width={80} height={60} rx={27} fill={INK} />
                </>
            )}
            {variant === 'arch' && (
                <>
                    <path
                        d="M60 6C76 22 106 32 106 64V98a14 14 0 0 1-14 14H28a14 14 0 0 1-14-14V64C14 32 44 22 60 6Z"
                        fill={`url(#${head})`}
                    />
                    <path
                        d="M60 19.7C72.6 32.4 96.3 40.3 96.3 65.6V92.4a11 11 0 0 1-11 11H34.7a11 11 0 0 1-11-11V65.6C23.7 40.3 47.4 32.4 60 19.7Z"
                        fill={INK}
                    />
                </>
            )}
            {variant === 'bubble' && (
                <path
                    d="M60 8c31 0 52 19 52 46s-21 46-52 46c-6 0-12-1-17-2-7 7-16 12-27 13 5-6 8-13 8-21C14 81 8 69 8 54 8 27 29 8 60 8Z"
                    fill={`url(#${head})`}
                />
            )}
            {mouth && !typing && (
                <path
                    d={mouth}
                    fill="none"
                    stroke={variant === 'bubble' ? INK : GLOW}
                    strokeWidth={5}
                    strokeLinecap="round"
                />
            )}
            {typing ? (
                [36, 60, 84].map((x) => <circle key={x} className="face-dot" cx={x} cy={54.5} r={7.5} fill={INK} />)
            ) : (
                <g className={searching ? 'face-look' : undefined}>
                    {[60 - apart, 60 + apart].map((x) => (
                        <g key={x}>
                            {glows && (
                                <rect
                                    x={x - rx - 4}
                                    y={y - ry - 4}
                                    width={(rx + 4) * 2}
                                    height={(ry + 4) * 2}
                                    rx={rx + 4}
                                    fill={GLOW}
                                    opacity={0.22}
                                />
                            )}
                            <rect
                                className={alive || searching ? 'face-eye' : undefined}
                                x={x - rx}
                                y={y - ry}
                                width={rx * 2}
                                height={ry * 2}
                                rx={rx}
                                fill={paint}
                            />
                        </g>
                    ))}
                </g>
            )}
        </svg>
    );
}
