import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, expect, test, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { ConnectorSettings } from './Connector';

vi.mock('@inertiajs/react', () => ({ Head: () => null, Link: () => null }));

afterEach(cleanup);

function show(enabled: boolean, readOnly: boolean, save = vi.fn()) {
    const setting = (key: string, value: boolean) => ({ key, value, default: false });

    renderWithMessages(
        <ConnectorSettings
            settings={[setting('mcp.enabled', enabled), setting('mcp.read_only', readOnly)]}
            address="https://enan.example/mcp"
            connections={2}
            save={save}
            disabled={false}
        />,
    );

    return save;
}

test('MCP-B22: while the connector is off, only its own switch and the connections show', () => {
    show(false, false);

    expect(screen.getAllByRole('checkbox')).toHaveLength(1);
    expect(screen.queryByText('https://enan.example/mcp')).toBeNull();
    expect(screen.getByText('2 active connections')).toBeTruthy();
});

test('MCP-B22: each switch saves its own setting', () => {
    const save = show(true, false);

    fireEvent.click(screen.getByRole('checkbox', { name: 'Claude connector' }));
    fireEvent.click(screen.getByRole('checkbox', { name: 'Read-only' }));

    expect(save.mock.calls).toEqual([[{ key: 'mcp.enabled', value: false }], [{ key: 'mcp.read_only', value: true }]]);
    expect(screen.getByText('https://enan.example/mcp')).toBeTruthy();
});
