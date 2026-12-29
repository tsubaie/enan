const ARABIC_RE = /[\u0600-\u06FF\u0750-\u077F\u08A0-\u08FF]/g;
const LATIN_RE = /[A-Za-z]/g;
const CITE_RE = /\[\[cite:([a-z_]+):([0-9a-fA-F-]+)\]\]/g;

/** Detect dominant script direction for a reply (`ASST-B04`: Arabic RTL, English LTR). */
export function detectTextDirection(text: string, fallback: 'rtl' | 'ltr'): 'rtl' | 'ltr' {
    const cleaned = text.replace(CITE_RE, '');
    const arabicCount = cleaned.match(ARABIC_RE)?.length ?? 0;
    const latinCount = cleaned.match(LATIN_RE)?.length ?? 0;

    if (arabicCount === 0 && latinCount === 0) {
        return fallback;
    }
    return arabicCount >= latinCount ? 'rtl' : 'ltr';
}
