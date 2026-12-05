import { cn } from '@/lib/cn';

/**
 * PEOPLE-A06: the first letter of the first two words. `Array.from` takes whole letters, so an
 * Arabic name gives its two letters and an emoji is not cut in half.
 */
export function initials(name: string) {
    return name
        .trim()
        .split(/\s+/u)
        .slice(0, 2)
        .map((word) => Array.from(word)[0] ?? '')
        .join('')
        .toLocaleUpperCase();
}

/** A hue that is the person's own: the same name always gets the same one, so nothing is stored. */
export function hueOf(name: string) {
    let hash = 0;

    for (const letter of name.trim().toLocaleLowerCase()) {
        hash = (hash * 31 + (letter.codePointAt(0) ?? 0)) >>> 0;
    }

    // Twelve hues a clear step apart, so two people rarely look alike and never almost alike.
    return (hash % 12) * 30;
}

/** PEOPLE-B15: the hues a person's mark can be given, a clear step apart. */
export const HUES = Array.from({ length: 12 }, (_, step) => step * 30);

/** The tint of a mark of that hue. OKLCH keeps every hue equally bright, so a blue reads as well as a yellow. */
export const tintOf = (hue: number) => `oklch(0.72 0.15 ${hue})`;

const sizes = {
    xs: 'size-5 text-[0.5625rem]',
    sm: 'size-8 text-xs',
    md: 'size-9 text-xs',
    lg: 'size-14 text-lg',
};

// A person's mark where their name is already beside it, so it says nothing to a screen reader.
type Props = {
    name: string;
    /** The hue chosen for this person; without one the mark takes the hue of the name. */
    hue?: number | null | undefined;
    /** The letters chosen for this person; without them the mark takes the name's. */
    letters?: string | null | undefined;
    size?: keyof typeof sizes;
};

export function Avatar({ name, hue, letters, size = 'md' }: Props) {
    const tint = tintOf(hue ?? hueOf(name));

    return (
        <span
            aria-hidden={true}
            // The ring is drawn inside the circle: a dropdown clips what it shows to its own line, which cut an outer ring.
            className={cn(
                'flex shrink-0 items-center justify-center rounded-full font-medium ring-1 ring-inset',
                sizes[size],
            )}
            // Mixed with the theme's own ink, so the letters stay readable on the tint in a dark or a light theme.
            style={{
                background: `color-mix(in oklab, ${tint} 24%, transparent)`,
                color: `color-mix(in oklab, ${tint} 45%, var(--color-text))`,
                // The ring takes its colour from here.
                ['--tw-ring-color' as string]: `color-mix(in oklab, ${tint} 35%, transparent)`,
            }}
        >
            <bdi>{letters || initials(name)}</bdi>
        </span>
    );
}
