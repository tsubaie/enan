import { useEffect } from 'react';

/** Keeps <html lang dir> in step with the page's language. */
export function useDocumentLanguage(locale: string, dir: 'ltr' | 'rtl') {
    // sync: external system — the document element sits outside React's tree.
    useEffect(() => {
        document.documentElement.lang = locale;
        document.documentElement.dir = dir;
    }, [locale, dir]);
}
