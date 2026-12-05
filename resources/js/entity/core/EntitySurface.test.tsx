import { cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { EntitySurface } from './EntitySurface';

afterEach(cleanup);

function surface(panel: string | null, close = vi.fn<() => void>()) {
    const open = vi.fn<() => void>();
    const view = render(
        <EntitySurface
            panel={panel}
            desktop={true}
            close={close}
            create={() => {}}
            clear={() => {}}
            narrowed={false}
            move={() => {}}
            rows={1}
            toolbar={null}
            list={
                <button type="button" data-row-id="a" onClick={open}>
                    Row
                </button>
            }
        >
            <h2>Record</h2>
        </EntitySurface>,
    );

    return { close, open, backdrop: view.container.querySelector<HTMLElement>('.entity-backdrop') };
}

describe('EntitySurface', () => {
    it('EP-B43: a press on the page behind an open record closes it and opens nothing', () => {
        const { close, open, backdrop } = surface('b');

        fireEvent.click(backdrop!);

        expect(close).toHaveBeenCalledOnce();
        expect(open).not.toHaveBeenCalled();
    });

    it('EP-B23: the backdrop covers the page and takes its presses', () => {
        const { backdrop } = surface('b');

        expect(backdrop?.tagName).toBe('BUTTON');
        expect(backdrop?.className).not.toContain('pointer-events-none');
    });

    it('draws no backdrop while no record is open', () => {
        expect(surface(null).backdrop).toBeNull();
    });
});
