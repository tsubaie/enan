import { act, cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { EntityComments } from './EntityComments';
import type { Comment } from './types';

afterEach(cleanup);

const comment = (id: string, body: string): Comment => ({
    id,
    author: { id: 'u', name: 'Noura' },
    body,
    created_at: '2026-12-02T09:30:00Z',
    pinned: false,
    likes: 0,
    liked: false,
    can_delete: false,
});

it('EP-B53: of more than two comments the first shows, and one "Show more" button opens the rest', () => {
    const comments = ['Third', 'Second', 'First'].map((body, index) => comment(String(index), body));

    renderWithMessages(<EntityComments comments={comments} canComment={false} submit={vi.fn()} />);

    const more = screen.getByRole('button', { name: 'Show more' });

    expect(screen.getByRole('heading', { level: 3 }).textContent).toBe('Comments3');
    expect(screen.getAllByRole('listitem').map((item) => item.textContent)).toEqual([
        expect.stringMatching(/^NNoura.*Third$/),
    ]);
    expect(screen.queryByRole('textbox')).toBeNull();

    fireEvent.click(more);

    expect(screen.getAllByRole('listitem')).toHaveLength(3);
    expect(more.textContent).toBe('Show less');
});

it('EP-B53: a comment is posted trimmed, and the box empties only when the post went through', async () => {
    const submit = vi.fn<(body: string) => Promise<void>>().mockRejectedValueOnce(new Error('offline'));

    renderWithMessages(<EntityComments comments={[]} canComment={true} submit={submit} />);

    const box = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Write a comment…' });
    const post = screen.getByRole<HTMLButtonElement>('button', { name: 'Post' });

    expect(post.disabled).toBe(true);

    fireEvent.change(box, { target: { value: '  The bank answered ' } });
    await act(async () => {
        fireEvent.click(post);
    });

    expect(submit).toHaveBeenCalledExactlyOnceWith('The bank answered');
    expect(box.value).toBe('  The bank answered ');

    submit.mockResolvedValue();
    await act(async () => {
        fireEvent.keyDown(box, { key: 'Enter', shiftKey: true });
    });

    // Shift+Enter is a new line, not a post.
    expect(submit).toHaveBeenCalledTimes(1);

    await act(async () => {
        fireEvent.keyDown(box, { key: 'Enter' });
    });

    expect(submit).toHaveBeenCalledTimes(2);
    expect(box.value).toBe('');
});

it('EP-B53: a record that cannot be commented on and has no comments shows no comments part', () => {
    const { container } = renderWithMessages(<EntityComments comments={[]} canComment={false} submit={vi.fn()} />);

    expect(container.textContent).toBe('');
});

it('EP-B53: a comment takes a thumbs-up and a pin, and the pinned comment is the one that shows when the rest fold', async () => {
    const like = vi.fn<(c: Comment, on: boolean) => Promise<void>>().mockResolvedValue();
    const pin = vi.fn<(c: Comment, on: boolean) => Promise<void>>().mockResolvedValue();
    const comments = [
        { ...comment('p', 'Decision'), pinned: true, likes: 2, liked: true },
        comment('c', 'Third'),
        comment('b', 'Second'),
        comment('a', 'First'),
    ];

    renderWithMessages(<EntityComments comments={comments} canComment={true} submit={vi.fn()} like={like} pin={pin} />);

    // The pinned one shows; the others wait behind "Show more".
    expect(screen.getAllByRole('listitem').map((item) => item.textContent)).toEqual([
        expect.stringMatching(/Decision/),
    ]);

    fireEvent.click(screen.getByRole('button', { name: 'Show more' }));

    const [liked, fresh] = screen.getAllByRole('button', { name: 'Like' });
    const [pinned] = screen.getAllByRole('button', { name: 'Pin' });

    expect(liked!.getAttribute('aria-pressed')).toBe('true');
    expect(liked!.textContent).toBe('👍2');
    expect(pinned!.getAttribute('aria-pressed')).toBe('true');

    await act(async () => {
        fireEvent.click(liked!);
        fireEvent.click(fresh!);
        fireEvent.click(pinned!);
    });

    expect(like.mock.calls.map(([c, on]) => [c.id, on])).toEqual([
        ['p', false],
        ['c', true],
    ]);
    expect(pin.mock.calls.map(([c, on]) => [c.id, on])).toEqual([['p', false]]);

    // The record's one pin is taken, so pinning another asks first.
    await act(async () => {
        fireEvent.click(screen.getAllByRole('button', { name: 'Pin' })[1]!);
    });

    expect(pin).toHaveBeenCalledTimes(1);
    expect(screen.getByText('Another comment is already pinned. This one will take its place.')).toBeTruthy();

    await act(async () => {
        fireEvent.click(screen.getByRole('button', { name: 'Pin this one' }));
    });

    expect(pin.mock.calls.at(-1)?.map((value) => (typeof value === 'boolean' ? value : value.id))).toEqual(['c', true]);
});

it('EP-B53: the count of what is left shows only near the limit of 1,000 characters', () => {
    renderWithMessages(<EntityComments comments={[]} canComment={true} submit={vi.fn()} />);

    const box = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Write a comment…' });

    expect(box.maxLength).toBe(1000);

    fireEvent.change(box, { target: { value: 'a'.repeat(799) } });
    expect(screen.queryByText(/characters? left/)).toBeNull();

    fireEvent.change(box, { target: { value: 'a'.repeat(999) } });

    const left = screen.getByText('1 character left');

    expect(box.getAttribute('aria-describedby')).toBe(left.parentElement?.id);
});

it('EP-B54: a typed @ offers the people, Enter writes the one chosen and does not post, and a mention reads as a pill', async () => {
    const submit = vi.fn<(body: string) => Promise<void>>().mockResolvedValue();
    const person = (full_name: string) => ({ id: full_name, full_name, color_hue: null, initials: null });

    const { container } = renderWithMessages(
        <EntityComments
            comments={[comment('a', 'Thanks @Sara for the figures')]}
            canComment={true}
            submit={submit}
            people={[person('Ali Hassan'), person('Sara')]}
        />,
    );
    const box = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Write a comment…' });

    // A comment already written names Sara, and shows her as a pill.
    expect(container.querySelector('mark.mention')?.textContent).toBe('Sara');

    fireEvent.focus(box);
    fireEvent.change(box, { target: { value: 'Ask @ali' } });

    // Only who is there is offered: a comment adds nobody to the directory.
    expect(screen.getAllByRole('option').map((option) => option.textContent)).toEqual(['AHAli Hassan']);

    fireEvent.keyDown(box, { key: 'Enter' });

    expect(submit).not.toHaveBeenCalled();
    expect(box.value).toBe('Ask @Ali Hassan\u2001 ');

    await act(async () => {
        fireEvent.keyDown(box, { key: 'Enter' });
    });

    // The room the box keeps after a mention is not part of the comment.
    expect(submit).toHaveBeenCalledExactlyOnceWith('Ask @Ali Hassan');
});

it('EP-B55: only a comment the reader may delete offers it, and it is deleted after the reader agrees', async () => {
    const remove = vi.fn<(c: Comment) => Promise<void>>().mockResolvedValue();
    const comments = [{ ...comment('b', 'Mine'), can_delete: true }, comment('a', 'Hers')];

    renderWithMessages(<EntityComments comments={comments} canComment={true} submit={vi.fn()} remove={remove} />);

    // One of the two comments is the reader's.
    expect(screen.getAllByRole('button', { name: 'Delete' })).toHaveLength(1);

    await act(async () => {
        fireEvent.click(screen.getByRole('button', { name: 'Delete' }));
    });

    expect(remove).not.toHaveBeenCalled();
    expect(screen.getByText('Delete this comment? It cannot be brought back.')).toBeTruthy();

    await act(async () => {
        fireEvent.click(screen.getAllByRole('button', { name: 'Delete' }).at(-1)!);
    });

    expect(remove.mock.calls.map(([c]) => c.id)).toEqual(['b']);
});
