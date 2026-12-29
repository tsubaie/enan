import { Bold, Heading2, Heading3, Italic, List, ListChecks, Minus, type LucideIcon } from 'lucide-react';
import { Fragment, type ReactNode, type RefObject } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Segmented } from '@/components/Segmented';

import { applyEdit, insertDivider, toggleHeading, toggleLines, wrapSelection, type Edit } from './keys';

type Make = (text: string, start: number, end: number) => Edit;

const tools: { label: string; icon: LucideIcon; make: Make; keys?: string }[] = [
    { label: 'headingTitle', icon: Heading2, make: (text, start, end) => toggleHeading(text, start, end, 2) },
    { label: 'headingSubtitle', icon: Heading3, make: (text, start, end) => toggleHeading(text, start, end, 3) },
    { label: 'bold', icon: Bold, make: (text, start, end) => wrapSelection(text, start, end, '**') },
    { label: 'italic', icon: Italic, make: (text, start, end) => wrapSelection(text, start, end, '*') },
    { label: 'bulletList', icon: List, make: (text, start, end) => toggleLines(text, start, end, 'bullet') },
    {
        label: 'checklist',
        icon: ListChecks,
        make: (text, start, end) => toggleLines(text, start, end, 'checklist'),
        keys: 'Ctrl+Shift+L',
    },
    { label: 'divider', icon: Minus, make: insertDivider },
];

type Props = {
    box: RefObject<HTMLTextAreaElement | null>;
    onChange: (draft: string) => void;
    /** Whether the text is being written: read, the row keeps its place without its tools. */
    writing: boolean;
    onWritingChange: (writing: boolean) => void;
    /** What the row offers at its far end besides formatting, such as a note's export (NOTES-B29). */
    end?: ReactNode;
};

// Ported from Enan's EditorToolbar (NOTES-B28): the formatting the expanded view offers beside the
// keys (B23), a row under the window's bar that stays put while the text scrolls. A press keeps focus in the text: leaving the textarea would
// commit it and show the preview.
export function EditorToolbar({ box, onChange, writing, onWritingChange, end }: Props) {
    const t = useTranslations('common');

    return (
        <div
            role="toolbar"
            aria-label={t('formatting')}
            // Solid: the text scrolls under it and must not show through.
            className="editor-toolbar sticky top-0 z-10 flex min-h-12 shrink-0 bg-popover flex-wrap items-center gap-1 border-b border-border/50 px-2 py-1 max-md:gap-2 max-md:px-4 max-md:py-2"
        >
            {writing &&
                tools.map((tool, index) => (
                    <Fragment key={tool.label}>
                        {(index === 2 || index === 4 || index === 6) && (
                            <span aria-hidden={true} className="mx-1 h-6 w-px bg-border max-md:hidden" />
                        )}
                        <Button
                            variant="ghost"
                            size="sm"
                            aria-label={t(tool.label)}
                            title={tool.keys ? `${t(tool.label)} (${tool.keys})` : t(tool.label)}
                            aria-keyshortcuts={tool.keys?.replace('Ctrl', 'Control')}
                            className="h-10 min-w-10 gap-2 px-3 text-sm pointer-coarse:h-11 pointer-coarse:min-w-11"
                            onPointerDown={(event) => event.preventDefault()}
                            onClick={() => {
                                const element = box.current;

                                if (element) {
                                    applyEdit(
                                        element,
                                        tool.make(element.value, element.selectionStart, element.selectionEnd),
                                        onChange,
                                    );
                                    element.focus();
                                }
                            }}
                        >
                            <tool.icon className="size-4.5" aria-hidden={true} />
                            <span className="max-sm:hidden">{t(tool.label)}</span>
                            {/* The shortcut is said where the tool is, so it is found without being looked for. */}
                            {tool.keys && (
                                <kbd
                                    dir="ltr"
                                    className="font-sans text-[10px] tracking-tight text-text-muted/80 max-lg:hidden"
                                >
                                    {tool.keys}
                                </kbd>
                            )}
                        </Button>
                    </Fragment>
                ))}
            {/* Says which of the two the reader is in, and is the plain way from one to the other. */}
            <span className="ms-auto flex items-center gap-2">
                <Segmented
                    label={t('mode')}
                    // The capsule keeps its height; a finger may land above or below it.
                    className="[&_label]:after:absolute [&_label]:after:inset-x-0 [&_label]:after:-inset-y-2 handheld:[&_label]:after:content-['']"
                    value={writing ? 'write' : 'read'}
                    options={[
                        { value: 'read', label: t('readMode') },
                        { value: 'write', label: t('writeMode') },
                    ]}
                    onChange={(mode) => onWritingChange(mode === 'write')}
                />
                {end}
            </span>
        </div>
    );
}
