import { act, cleanup, fireEvent, screen } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { COMMIT_AFTER, MarkdownField } from './MarkdownField';

afterEach(() => {
    cleanup();
    vi.useRealTimers();
});

const html =
    '<ul data-sourcepos="1:1-2:10"><li data-sourcepos="1:1-1:9"><input type="checkbox" disabled=""> one</li><li data-sourcepos="2:1-2:10"><input type="checkbox" checked="" disabled=""> <a href="https://enan.test">two</a></li></ul>';

const mount = (value = '- [ ] one\n- [x] two', props: { readOnly?: boolean; toolbar?: boolean } = {}) => {
    const save = vi.fn<(value: string | null) => void>();
    const toggle = vi.fn<(index: number) => void>();

    renderWithMessages(
        <MarkdownField
            value={value}
            html={value ? html : ''}
            label="Content"
            placeholder="Write the note…"
            save={save}
            toggle={toggle}
            {...props}
        />,
    );

    return { save, toggle };
};

const box = () => screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Content' });

describe('MarkdownField', () => {
    it('NOTES-B25: a box is a real checkbox named after its item, and a click on it asks for that box alone', () => {
        const { save, toggle } = mount();
        const second = screen.getByRole<HTMLInputElement>('checkbox', { name: 'two' });

        expect(second.disabled).toBe(false);

        fireEvent.click(second);

        expect(toggle).toHaveBeenCalledExactlyOnceWith(1);
        // The text was not opened, and the box waits for the saved note before it changes.
        expect(screen.queryByRole('textbox')).toBeNull();
        expect(second.checked).toBe(true);
        expect(save).not.toHaveBeenCalled();
    });

    it('NOTES-B07: a click on the text opens the Markdown there, a link stays a link, and leaving saves once', () => {
        const { save } = mount();

        fireEvent.click(screen.getByRole('link', { name: 'two' }));
        expect(screen.queryByRole('textbox')).toBeNull();

        fireEvent.click(screen.getByText('one'));
        expect(box().value).toBe('- [ ] one\n- [x] two');
        expect(document.activeElement).toBe(box());
        expect(box().selectionStart).toBe('- [ ] one'.length);

        fireEvent.change(box(), { target: { value: '- [ ] one\n- [x] two\n- [ ] three  ' } });
        fireEvent.blur(box());

        expect(save).toHaveBeenCalledExactlyOnceWith('- [ ] one\n- [x] two\n- [ ] three');
        // Until the save answers, the words as typed.
        expect(screen.getByText(/three/).textContent).toBe('- [ ] one\n- [x] two\n- [ ] three  ');
    });

    it('a block with no letters takes the page’s direction, not left-to-right', () => {
        renderWithMessages(
            <MarkdownField
                value="@\n\nبند"
                html='<p dir="auto">@</p><p dir="auto">بند</p>'
                label="Content"
                placeholder=""
                save={() => {}}
                toggle={() => {}}
            />,
        );

        expect([...document.querySelectorAll('p')].map((item) => item.getAttribute('dir'))).toEqual([null, 'auto']);
    });

    it('NOTES-B25: the keyboard reaches the text through a button beside it', () => {
        mount();
        fireEvent.click(screen.getByRole('button', { name: 'Click to write…' }));

        expect(document.activeElement).toBe(box());
    });

    it('NOTES-B24: a draft is saved five seconds after it first differs, whatever is typed meanwhile', () => {
        vi.useFakeTimers();

        const { save } = mount('');

        fireEvent.focus(box());
        fireEvent.change(box(), { target: { value: 'a' } });
        act(() => void vi.advanceTimersByTime(COMMIT_AFTER - 1000));
        fireEvent.change(box(), { target: { value: 'ab' } });
        expect(save).not.toHaveBeenCalled();

        act(() => void vi.advanceTimersByTime(1000));
        expect(save).toHaveBeenCalledExactlyOnceWith('ab');

        // Leaving with nothing new does not send the same text again.
        fireEvent.blur(box());
        expect(save).toHaveBeenCalledTimes(1);
    });

    it('NOTES-B24: the answer to its own save leaves a draft that has moved on alone; another change re-bases it', () => {
        function Record() {
            const [saved, setSaved] = useState('one');

            return (
                <>
                    <MarkdownField
                        value={saved}
                        html="<p>x</p>"
                        label="Content"
                        placeholder=""
                        save={() => {}}
                        toggle={() => {}}
                    />
                    <button onClick={() => setSaved('one two')}>mine</button>
                    <button onClick={() => setSaved('theirs')}>theirs</button>
                </>
            );
        }

        vi.useFakeTimers();
        renderWithMessages(<Record />);
        fireEvent.click(screen.getByText('x'));
        fireEvent.change(box(), { target: { value: 'one two' } });
        act(() => void vi.advanceTimersByTime(COMMIT_AFTER));
        fireEvent.change(box(), { target: { value: 'one two three' } });
        fireEvent.click(screen.getByRole('button', { name: 'mine' }));

        expect(box().value).toBe('one two three');

        fireEvent.click(screen.getByRole('button', { name: 'theirs' }));

        expect(box().value).toBe('theirs');
    });

    it('NOTES-B23: Enter continues a list, and Esc leaves the text without reaching what holds it', () => {
        const { save } = mount('');
        const outer = vi.fn();

        document.addEventListener('keydown', outer);
        fireEvent.focus(box());
        fireEvent.change(box(), { target: { value: '- one' } });
        box().setSelectionRange(5, 5);
        fireEvent.keyDown(box(), { key: 'Enter' });

        expect(box().value).toBe('- one\n- ');

        const field = box();

        field.focus();
        fireEvent.keyDown(field, { key: 'Escape' });
        document.removeEventListener('keydown', outer);

        // The page heard Enter and not Esc.
        expect(outer).toHaveBeenCalledTimes(1);
        // The keyboard is left on the field, not on the page: inside a dialog the next Esc is the dialog's.
        expect(document.activeElement?.contains(screen.getByText(/- one/))).toBe(true);
        expect(save).toHaveBeenCalledWith('- one\n-');
    });

    it('NOTES-B28: the formatting row is there in the expanded view, and works only while writing', () => {
        mount('', { toolbar: true });
        expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Bold' }).disabled).toBe(true);

        fireEvent.focus(box());
        fireEvent.change(box(), { target: { value: 'budget' } });
        box().setSelectionRange(0, 6);
        fireEvent.click(screen.getByRole('button', { name: 'Bold' }));

        expect(box().value).toBe('**budget**');
    });

    it('NOTES-B24: a draft is saved when the field is taken away without being left, and only once', () => {
        const { save } = mount('');

        fireEvent.focus(box());
        fireEvent.change(box(), { target: { value: 'typed, then Back' } });
        cleanup();

        expect(save).toHaveBeenCalledExactlyOnceWith('typed, then Back');
    });

    it('a note in the trash is read: its boxes are inert and its text does not open', () => {
        const { toggle } = mount(undefined, { readOnly: true });

        expect(screen.getByRole<HTMLInputElement>('checkbox', { name: 'one' }).disabled).toBe(true);

        fireEvent.click(screen.getByText('one'));

        expect(screen.queryByRole('textbox')).toBeNull();
        expect(screen.queryByRole('button', { name: 'Click to write…' })).toBeNull();
        expect(toggle).not.toHaveBeenCalled();
    });
});
