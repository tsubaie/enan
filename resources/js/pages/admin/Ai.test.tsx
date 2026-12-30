import { cleanup, fireEvent, screen, within } from '@testing-library/react';
import { afterEach, expect, test, vi } from 'vite-plus/test';

import { posted } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import { AiControlPlane } from './Ai';
import type { AiOverview } from './ai-types';
import type { Setting } from './types';

const visit = vi.fn();
const reload = vi.fn();
const replace = vi.fn();

vi.mock('@inertiajs/react', async () => {
    const { Form } = await import('@/testing/inertia');
    return {
        Form,
        Head: () => null,
        Link: () => null,
        router: {
            visit: (...args: unknown[]) => visit(...args),
            reload: (...args: unknown[]) => reload(...args),
            replace: (...args: unknown[]) => replace(...args),
        },
        usePage: () => ({ flash: {}, url: '/admin/ai' }),
    };
});

afterEach(() => {
    cleanup();
    visit.mockReset();
    reload.mockReset();
    replace.mockReset();
    window.location.hash = '';
});

function makeSettings(overrides: Partial<Record<string, unknown>> = {}): Setting[] {
    const defaults: Record<string, unknown> = {
        'ai.enabled': false,
        'ai.access': 'everyone',
        'ai.access_members': [],
        'ai.local_only': false,
        'ai.failover_enabled': false,
        'ai.monthly_budget_micros': 50_000_000,
        'ai.budget_warning_percent': 80,
        'ai.voice_retention_mode': 'review_or_days',
        'ai.voice_retention_days': 7,
        'ai.transcript_retention_days': 7,
        'ai.semantic_search_enabled': false,
        'ai.semantic_indexing_paused': false,
        'ai.semantic_approved_destination': null,
        'ai.semantic_backfill_budget_micros': 5_000_000,
        'ai.assistant_chat_enabled': false,
        'ai.assistant_chat_monthly_budget_micros': null,
        ...overrides,
    };

    return Object.entries(defaults).map(([key, value]) => ({ key, value, default: value }));
}

function connection(provider: AiOverview['connections'][number]['provider'], destination: string) {
    return {
        provider,
        credentials_unreadable: false,
        endpoint_blocked_reason: null,
        destination_label: destination,
        base_url: null,
        is_local: false,
    };
}

function makeOverview(overrides: Partial<AiOverview> = {}): AiOverview {
    return {
        members: [{ id: 'm1', name: 'Sara' }],
        connections: [connection('openrouter', 'openrouter.ai')],
        slots: [
            {
                slot: 'text_primary',
                modality: 'text',
                configured: true,
                credentials_unreadable: false,
                endpoint_blocked_reason: null,
                provider: 'openrouter',
                model: 'anthropic/claude-sonnet-4.6',
                destination_label: 'openrouter.ai',
                is_local: false,
                capabilities: {
                    streaming: true,
                    structured_output: true,
                    tools: true,
                    transcription: false,
                    embeddings: false,
                    mixed_ar_en: false,
                    diarization: false,
                },
                pricing: {
                    kind: 'text_tokens',
                    input_micros_per_million: 3_000_000,
                    output_micros_per_million: 15_000_000,
                },
                last_tested_at: '2026-12-23T08:00:00Z',
                last_test_ok: true,
                last_test_error: null,
                updated_at: '2026-12-23T08:00:00Z',
                estimated_price: false,
            },
            {
                slot: 'text_fallback',
                modality: 'text',
                configured: false,
                credentials_unreadable: false,
                endpoint_blocked_reason: null,
                provider: null,
                model: null,
                destination_label: null,
                is_local: false,
                capabilities: null,
                pricing: null,
                last_tested_at: null,
                last_test_ok: null,
                last_test_error: null,
                updated_at: null,
                estimated_price: false,
            },
            {
                slot: 'speech_primary',
                modality: 'speech',
                configured: false,
                credentials_unreadable: false,
                endpoint_blocked_reason: null,
                provider: null,
                model: null,
                destination_label: null,
                is_local: false,
                capabilities: null,
                pricing: null,
                last_tested_at: null,
                last_test_ok: null,
                last_test_error: null,
                updated_at: null,
                estimated_price: false,
            },
            {
                slot: 'speech_fallback',
                modality: 'speech',
                configured: false,
                credentials_unreadable: false,
                endpoint_blocked_reason: null,
                provider: null,
                model: null,
                destination_label: null,
                is_local: false,
                capabilities: null,
                pricing: null,
                last_tested_at: null,
                last_test_ok: null,
                last_test_error: null,
                updated_at: null,
                estimated_price: false,
            },
            {
                slot: 'embedding_primary',
                modality: 'embedding',
                configured: false,
                credentials_unreadable: false,
                endpoint_blocked_reason: null,
                provider: null,
                model: null,
                destination_label: null,
                is_local: false,
                capabilities: null,
                pricing: null,
                last_tested_at: null,
                last_test_ok: null,
                last_test_error: null,
                updated_at: null,
                estimated_price: false,
            },
        ],
        destinations: {
            local_only: false,
            failover_enabled: false,
            text: {
                configured: true,
                blocked_by_local_only: false,
                unusable_reason: null,
                provider: 'openrouter',
                model: 'anthropic/claude-sonnet-4.6',
                destination_kind: 'external',
                destination_label: 'openrouter.ai',
            },
            speech: {
                configured: false,
                blocked_by_local_only: false,
                unusable_reason: null,
                provider: null,
                model: null,
                destination_kind: null,
                destination_label: null,
            },
            embedding: {
                configured: false,
                blocked_by_local_only: false,
                unusable_reason: null,
                provider: null,
                model: null,
                destination_kind: null,
                destination_label: null,
            },
        },
        semantic_search: {
            refinement_enabled: false,
            aliases_enabled: false,
            aliases_indexed: 0,
            aliases_failed: 0,
            refinement_target: null,
            pgvector_available: true,
            enabled: false,
            paused: false,
            needs_reapproval: false,
            eligible_modules: [
                { module: 'tasks', count: 12 },
                { module: 'notes', count: 4 },
                { module: 'people', count: 6 },
                { module: 'committees', count: 2 },
                { module: 'committee_decisions', count: 3 },
                { module: 'kpis', count: 5 },
            ],
            total_eligible_records: 32,
            indexed_records: 0,
            indexing_in_progress: false,
            estimated_backfill_micros: null,
            estimated_price: false,
        },
        usage: {
            month: '2026-12',
            limit_micros: 50_000_000,
            warning_percent: 80,
            spent_micros: 42_000_000,
            reserved_micros: 250_000,
            uncertain_micros: 250_000,
            remaining_micros: 7_750_000,
            approaching_limit: true,
            limit_reached: false,
            uncertain_run_count: 1,
            uncertain_runs: [
                {
                    id: '0195c200-0000-7000-8000-000000000999',
                    capability: 'connection_test',
                    provider: 'openrouter',
                    model: 'anthropic/claude-sonnet-4.6',
                    uncertain_micros: 250_000,
                    created_at: '2026-12-23T08:10:00Z',
                },
            ],
            by_capability: [
                {
                    capability: 'connection_test',
                    run_count: 2,
                    spent_micros: 500,
                    input_tokens: 40,
                    output_tokens: 10,
                    audio_seconds: 0,
                },
            ],
            assistant_chat: {
                limit_micros: null,
                spent_micros: 0,
                reserved_micros: 0,
                remaining_micros: null,
                limit_reached: false,
                run_count: 0,
            },
            assistant_call: {
                limit_micros: null,
                spent_micros: 0,
                reserved_micros: 0,
                remaining_micros: null,
                limit_reached: false,
                run_count: 0,
            },
        },
        catalog: [
            {
                provider: 'openrouter',
                modality: 'text',
                model: 'anthropic/claude-sonnet-4.6',
                label: 'Claude Sonnet 4.6 (OpenRouter)',
                retires_on: null,
                estimated_price: false,
                recommended: false,
                capabilities: {
                    streaming: true,
                    structured_output: true,
                    tools: true,
                    transcription: false,
                    embeddings: false,
                    mixed_ar_en: false,
                    diarization: false,
                },
                pricing: {
                    kind: 'text_tokens',
                    input_micros_per_million: 3_000_000,
                    output_micros_per_million: 15_000_000,
                },
            },
            {
                provider: 'openrouter',
                modality: 'text',
                model: 'openai/gpt-4o-mini',
                label: 'GPT-4o mini (OpenRouter)',
                retires_on: null,
                estimated_price: false,
                recommended: false,
                capabilities: {
                    streaming: true,
                    structured_output: true,
                    tools: true,
                    transcription: false,
                    embeddings: false,
                    mixed_ar_en: false,
                    diarization: false,
                },
                pricing: {
                    kind: 'text_tokens',
                    input_micros_per_million: 150_000,
                    output_micros_per_million: 600_000,
                },
            },
        ],
        allow_private: false,
        approved_local_endpoints: [],
        ...overrides,
    };
}

function show(ai: AiOverview, settings = makeSettings(), save = vi.fn()) {
    renderWithMessages(<AiControlPlane settings={settings} ai={ai} save={save} disabled={false} />);
    return save;
}

const open = (name: RegExp) => fireEvent.click(screen.getByRole('button', { name }));
const openTab = (name: string) => fireEvent.click(screen.getByRole('tab', { name }));

test('AI-B01 and AI-B03: a connected provider, its model and where the data goes', () => {
    const save = show(makeOverview());
    const writing = screen.getByRole('region', { name: 'Writing' });

    expect(screen.getByText('Connected')).toBeTruthy();
    // One line says which, and opens to change it.
    expect(within(writing).getByText(/Claude Sonnet 4.6/).parentElement?.textContent).toContain('OpenRouter');
    expect(within(writing).queryByRole('combobox')).toBeNull();
    open(/Change the model for Writing/);
    expect(within(writing).getByRole('combobox', { name: 'Provider' }).textContent).toContain('OpenRouter');
    expect(within(writing).getByRole('combobox', { name: 'Model' }).textContent).toContain('Claude Sonnet 4.6');
    expect(screen.getByText('openrouter.ai')).toBeTruthy();
    expect(screen.getByText('Test passed')).toBeTruthy();
    // Speech has no connected provider that can do it, so it says which would.
    expect(screen.getByText(/Needs OpenAI, Gemini, ElevenLabs/)).toBeTruthy();
    // Privacy and spending wait behind their tabs.
    expect(screen.queryByRole('checkbox', { name: 'Local-only processing' })).toBeNull();
    expect(screen.queryByRole('region', { name: 'Monthly budget and usage' })).toBeNull();

    fireEvent.click(screen.getByRole('checkbox', { name: 'Enable AI assistance' }));
    openTab('Privacy');
    expect(replace).toHaveBeenCalledWith(expect.objectContaining({ url: '/admin/ai#privacy' }));
    fireEvent.click(screen.getByRole('checkbox', { name: 'Local-only processing' }));

    expect(save.mock.calls).toEqual([[{ key: 'ai.enabled', value: true }], [{ key: 'ai.local_only', value: true }]]);
});

test('AI-B02: connecting asks only for the provider and its key', () => {
    show(makeOverview({ connections: [] }));

    expect(screen.getByText('Connect a provider to choose models.')).toBeTruthy();
    expect(screen.queryByRole('combobox', { name: 'Model' })).toBeNull();
    fireEvent.change(screen.getByLabelText('API key'), { target: { value: 'test-key' } });
    fireEvent.click(screen.getByRole('button', { name: 'Connect' }));

    expect(posted).toHaveBeenCalledWith('/admin/ai/providers/openai', { api_key: 'test-key' });
});

test('AI-B02: OpenAI and Gemini are recommended until both are connected, and whenever one is added', () => {
    const advice = /highly recommend OpenAI and Google Gemini/;
    show(makeOverview());
    expect(screen.getByText(advice).textContent).toContain('only for writing and search');
    cleanup();

    show(
        makeOverview({
            connections: [
                connection('openai', 'api.openai.com'),
                connection('gemini', 'generativelanguage.googleapis.com'),
            ],
        }),
    );
    expect(screen.queryByText(advice)).toBeNull();
    open(/Add provider/);
    expect(screen.getByText(advice)).toBeTruthy();
});

test('AI-B03: a backup appears only when asked for, and local-only is flagged beside the model', () => {
    show(makeOverview(), makeSettings({ 'ai.local_only': true }));
    const writing = screen.getByRole('region', { name: 'Writing' });

    expect(screen.getByText(/Blocked: local-only processing is on/)).toBeTruthy();
    open(/Change the model for Writing/);
    expect(screen.queryByText(/Backup model/)).toBeNull();
    open(/Add backup/);
    expect(screen.getByText(/Backup model/)).toBeTruthy();
    expect(within(writing).getAllByRole('combobox', { name: 'Model' })).toHaveLength(2);
});

test('AI-B04 and AI-B21: a link to the budget opens it; it releases uncertain holds and refuses an invalid limit', () => {
    window.location.hash = '#budget';
    const save = show(makeOverview());
    const spending = screen.getByRole('region', { name: 'Monthly budget and usage' });

    expect(screen.getByText(/reached 80% of the workspace limit/i)).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Release hold' })).toBeTruthy();
    expect(screen.getByRole('region', { name: 'Where it went this month' }).textContent).toContain('Connection tests');
    fireEvent.change(within(spending).getByLabelText('Monthly limit (USD)'), { target: { value: '-10' } });
    fireEvent.click(within(spending).getAllByRole('button', { name: 'Save changes' })[0]);

    expect(within(spending).getByText(/between 0 and 10,000 USD/i)).toBeTruthy();
    expect(screen.queryByText('connection_test')).toBeNull();
    expect(save).not.toHaveBeenCalled();
});

test('AI-B11: a retiring, estimated model is labelled and hosted providers take no typed ID', () => {
    const overview = makeOverview();
    const [slot] = overview.slots;
    const [entry] = overview.catalog;

    show(
        makeOverview({
            slots: [{ ...slot, estimated_price: true }],
            catalog: [{ ...entry, retires_on: '2027-01-14' }],
        }),
    );

    expect(screen.getByText(/Retires on 2027-01-14/)).toBeTruthy();
    open(/Change the model for Writing/);
    expect(screen.getByText(/Estimated price/)).toBeTruthy();
    expect(screen.queryByText('Other model ID…')).toBeNull();
});

test('AI-B14: selected access lists members and saves who is ticked', () => {
    const save = show(makeOverview(), makeSettings({ 'ai.access': 'selected' }));

    fireEvent.click(screen.getByRole('checkbox', { name: 'Sara' }));

    expect(save).toHaveBeenCalledWith({ key: 'ai.access_members', value: ['m1'] });
});

test('AI-B02: Add provider is hidden once every supported provider is connected', () => {
    show(
        makeOverview({
            connections: [
                connection('anthropic', 'api.anthropic.com'),
                connection('openai', 'api.openai.com'),
                connection('gemini', 'generativelanguage.googleapis.com'),
                connection('openrouter', 'openrouter.ai'),
                connection('elevenlabs', 'api.elevenlabs.io'),
                connection('ollama', '127.0.0.1:11434'),
                connection('openai_compatible', 'gateway.example.com'),
            ],
        }),
    );

    expect(screen.queryByRole('button', { name: 'Add provider' })).toBeNull();
});

test('SEARCH-B13: a server without pgvector names the image and command that add it', () => {
    const command = 'docker compose pull postgres && docker compose up -d postgres';
    show(makeOverview({ semantic_search: { ...makeOverview().semantic_search, pgvector_available: false } }));
    expect(screen.getByText(/pgvector\/pgvector:pg19/)).toBeTruthy();
    expect(screen.getByText(command)).toBeTruthy();

    cleanup();
    show(makeOverview());
    expect(screen.queryByText(command)).toBeNull();
});

test('AI-B15: semantic search shows consent summary, backfill cap, reapproval, pause, and clear controls', () => {
    const base = makeOverview();
    const save = show(
        makeOverview({
            destinations: {
                ...base.destinations,
                embedding: {
                    configured: true,
                    blocked_by_local_only: false,
                    unusable_reason: null,
                    provider: 'openrouter',
                    model: 'openai/text-embedding-3-small',
                    destination_kind: 'external',
                    destination_label: 'openrouter.ai',
                },
            },
            semantic_search: {
                ...base.semantic_search,
                estimated_backfill_micros: 200,
            },
        }),
    );
    openTab('Search');

    expect(screen.getByText(/What is included \(32 records\)/)).toBeTruthy();
    expect(screen.getByText(/Private voice recordings, unapproved AI drafts, and deleted items/)).toBeTruthy();
    expect(screen.getByText('$0.0002')).toBeTruthy();

    fireEvent.click(screen.getByRole('checkbox', { name: 'Enable search by meaning' }));
    expect(visit).toHaveBeenCalledWith(
        '/admin/ai/semantic-search',
        expect.objectContaining({ method: 'put', data: { action: 'enable' } }),
    );

    fireEvent.change(screen.getByLabelText('Indexing spending cap (USD)'), { target: { value: '12' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save changes' }));
    expect(save).toHaveBeenCalledWith({ key: 'ai.semantic_backfill_budget_micros', value: 12_000_000 });

    cleanup();
    visit.mockReset();

    show(
        makeOverview({
            destinations: {
                ...base.destinations,
                embedding: {
                    configured: true,
                    blocked_by_local_only: false,
                    unusable_reason: null,
                    provider: 'openrouter',
                    model: 'openai/text-embedding-3-small',
                    destination_kind: 'external',
                    destination_label: 'openrouter.ai',
                },
            },
            semantic_search: {
                ...base.semantic_search,
                enabled: true,
                needs_reapproval: true,
            },
        }),
        makeSettings({ 'ai.enabled': true }),
    );
    openTab('Search');

    expect(screen.getByText(/will re-index your eligible records using the new model/i)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Renew approval' }));
    expect(visit).toHaveBeenCalledWith(
        '/admin/ai/semantic-search',
        expect.objectContaining({ method: 'put', data: { action: 'enable' } }),
    );

    // Turning the toggle off disables search by meaning.
    fireEvent.click(screen.getByRole('checkbox', { name: 'Enable search by meaning' }));
    expect(visit).toHaveBeenCalledWith(
        '/admin/ai/semantic-search',
        expect.objectContaining({ method: 'put', data: { action: 'disable' } }),
    );

    fireEvent.click(screen.getByRole('button', { name: 'Pause indexing' }));
    expect(visit).toHaveBeenCalledWith(
        '/admin/ai/semantic-search',
        expect.objectContaining({ method: 'put', data: { action: 'pause' } }),
    );

    fireEvent.click(screen.getByRole('button', { name: 'Clear search index' }));
    fireEvent.click(screen.getByRole('button', { name: 'Clear search index' }));
    expect(visit).toHaveBeenCalledWith(
        '/admin/ai/semantic-search/index',
        expect.objectContaining({ method: 'delete' }),
    );

    // Turning on local-only or leaving AI disabled never displays a misleading green "Active" badge.
    cleanup();
    show(
        makeOverview({
            destinations: {
                ...base.destinations,
                local_only: true,
                embedding: {
                    configured: true,
                    blocked_by_local_only: true,
                    unusable_reason: null,
                    provider: 'openrouter',
                    model: 'openai/text-embedding-3-small',
                    destination_kind: 'external',
                    destination_label: 'openrouter.ai',
                },
            },
            semantic_search: { ...base.semantic_search, enabled: true },
        }),
        makeSettings({ 'ai.enabled': true, 'ai.local_only': true }),
    );
    openTab('Search');
    expect(screen.getByText('Blocked by local-only')).toBeTruthy();
    expect(screen.queryByText('Active')).toBeNull();

    cleanup();
    show(
        makeOverview({
            destinations: {
                ...base.destinations,
                embedding: {
                    configured: true,
                    blocked_by_local_only: false,
                    unusable_reason: null,
                    provider: 'openrouter',
                    model: 'openai/text-embedding-3-small',
                    destination_kind: 'external',
                    destination_label: 'openrouter.ai',
                },
            },
            semantic_search: { ...base.semantic_search, enabled: true },
        }),
        makeSettings({ 'ai.enabled': false }),
    );
    openTab('Search');
    expect(screen.getByText('Waiting for AI')).toBeTruthy();
    expect(screen.queryByText('Active')).toBeNull();

    // Indexing progress bar shows in-progress counts and percentage while background backfill runs.
    cleanup();
    show(
        makeOverview({
            destinations: {
                ...base.destinations,
                embedding: {
                    configured: true,
                    blocked_by_local_only: false,
                    unusable_reason: null,
                    provider: 'openai',
                    model: 'text-embedding-3-small',
                    destination_kind: 'external',
                    destination_label: 'api.openai.com',
                },
            },
            semantic_search: {
                ...base.semantic_search,
                enabled: true,
                total_eligible_records: 32,
                indexed_records: 16,
                indexing_in_progress: true,
            },
        }),
        makeSettings({ 'ai.enabled': true }),
    );
    openTab('Search');
    expect(screen.getByText('Indexing…')).toBeTruthy();
    expect(screen.getByRole('progressbar', { name: 'Indexing progress' }).getAttribute('aria-valuenow')).toBe('50');
    expect(screen.getByText(/16 of 32 records \(50%\)/)).toBeTruthy();
    expect(screen.getByText(/Indexing in background/)).toBeTruthy();

    // Once complete, the progress bar disappears and a single "Up to date · 32/32" badge is shown.
    cleanup();
    show(
        makeOverview({
            destinations: {
                ...base.destinations,
                embedding: {
                    configured: true,
                    blocked_by_local_only: false,
                    unusable_reason: null,
                    provider: 'openai',
                    model: 'text-embedding-3-small',
                    destination_kind: 'external',
                    destination_label: 'api.openai.com',
                },
            },
            semantic_search: {
                ...base.semantic_search,
                enabled: true,
                total_eligible_records: 32,
                indexed_records: 32,
                indexing_in_progress: false,
            },
        }),
        makeSettings({ 'ai.enabled': true }),
    );
    openTab('Search');
    expect(screen.queryByRole('progressbar', { name: 'Indexing progress' })).toBeNull();
    expect(screen.getByText('Up to date')).toBeTruthy();
    expect(screen.getByText(/32\/32/)).toBeTruthy();
});

test('AI-B16: translation and ranking require approval for the displayed text model', () => {
    const base = makeOverview();
    show(
        makeOverview({
            semantic_search: { ...base.semantic_search, enabled: true, refinement_target: 'approved-target' },
        }),
        makeSettings({ 'ai.enabled': true }),
    );
    openTab('Search');
    open(/Arabic and English matching/);
    expect(screen.getByText(/Each search can add two paid text requests/).textContent).toContain('openrouter.ai');
    fireEvent.click(screen.getByRole('checkbox', { name: 'Translate and rank search results' }));
    expect(visit).toHaveBeenCalledWith(
        '/admin/ai/semantic-search',
        expect.objectContaining({ method: 'put', data: { action: 'refine', target: 'approved-target' } }),
    );
});

test('AI-B20: bilingual indexing requires separate approval for the displayed model', () => {
    const base = makeOverview();
    show(
        makeOverview({
            semantic_search: { ...base.semantic_search, enabled: true, refinement_target: 'approved-target' },
        }),
        makeSettings({ 'ai.enabled': true }),
    );
    openTab('Search');
    open(/Arabic and English matching/);
    expect(screen.getByText(/Each new or changed record/).textContent).toContain('openrouter.ai');
    fireEvent.click(screen.getByRole('checkbox', { name: 'Index Arabic and English keywords' }));
    expect(visit).toHaveBeenCalledWith(
        '/admin/ai/semantic-search',
        expect.objectContaining({ method: 'put', data: { action: 'aliases', target: 'approved-target' } }),
    );
});

test('AI-B20: a keyword count that only lags offers no retry', () => {
    const base = makeOverview();
    const lagging = { ...base.semantic_search, enabled: true, indexed_records: 32, aliases_enabled: true };
    show(makeOverview({ semantic_search: lagging }), makeSettings({ 'ai.enabled': true }));
    openTab('Search');
    expect(screen.queryByRole('button', { name: 'Index missing records' })).toBeNull();
});

test('AI-B20: keywords given up on offer a retry when every vector is indexed', () => {
    const base = makeOverview();
    show(
        makeOverview({
            destinations: {
                ...base.destinations,
                embedding: {
                    ...base.destinations.embedding,
                    configured: true,
                    model: 'text-embedding-3-large',
                    destination_label: 'api.openai.com',
                },
            },
            semantic_search: {
                ...base.semantic_search,
                enabled: true,
                indexed_records: 32,
                refinement_target: 'approved-target',
                aliases_enabled: true,
                aliases_indexed: 30,
                aliases_failed: 2,
            },
        }),
        makeSettings({ 'ai.enabled': true }),
    );
    openTab('Search');
    fireEvent.click(screen.getByRole('button', { name: 'Index missing records' }));
    expect(visit).toHaveBeenCalledWith(
        '/admin/ai/semantic-search',
        expect.objectContaining({ method: 'put', data: { action: 'resume' } }),
    );
});

test('AI-B20: keywords given up on offer no retry while AI is off', () => {
    const base = makeOverview();
    show(
        makeOverview({
            destinations: {
                ...base.destinations,
                embedding: {
                    ...base.destinations.embedding,
                    configured: true,
                    model: 'text-embedding-3-large',
                    destination_label: 'api.openai.com',
                },
            },
            semantic_search: {
                ...base.semantic_search,
                enabled: true,
                indexed_records: 32,
                refinement_target: 'approved-target',
                aliases_enabled: true,
                aliases_indexed: 30,
                aliases_failed: 2,
            },
        }),
        makeSettings({ 'ai.enabled': false }),
    );
    openTab('Search');
    expect(screen.queryByRole('button', { name: 'Index missing records' })).toBeNull();
});

test('AI-B15: an empty idle index offers backfill without claiming to be running', () => {
    const base = makeOverview();
    show(
        makeOverview({
            destinations: {
                ...base.destinations,
                embedding: {
                    ...base.destinations.embedding,
                    configured: true,
                    model: 'text-embedding-3-large',
                    destination_label: 'api.openai.com',
                },
            },
            semantic_search: {
                ...base.semantic_search,
                enabled: true,
                indexed_records: 0,
                indexing_in_progress: false,
            },
        }),
        makeSettings({ 'ai.enabled': true }),
    );
    openTab('Search');
    expect(screen.getByText('Waiting to index')).toBeTruthy();
    expect(screen.queryByText(/Indexing in background/)).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Index missing records' }));
    expect(visit).toHaveBeenCalledWith(
        '/admin/ai/semantic-search',
        expect.objectContaining({ method: 'put', data: { action: 'resume' } }),
    );
});

test('AI-B02: a key is replaced, or its provider removed, only after asking to manage it', () => {
    show(makeOverview());
    expect(screen.queryByLabelText('New API key')).toBeNull();
    open(/Manage OpenRouter/);
    fireEvent.change(screen.getByLabelText('New API key'), { target: { value: 'new-key' } });
    fireEvent.click(screen.getByRole('button', { name: 'Replace key' }));
    expect(posted).toHaveBeenCalledWith('/admin/ai/providers/openrouter', { api_key: 'new-key' });
});

test('AI-B02: a provider is removed only once that is confirmed', () => {
    show(makeOverview());
    open(/Manage OpenRouter/);
    open(/Remove OpenRouter/);
    expect(visit).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'Remove' }));
    expect(visit).toHaveBeenCalledWith('/admin/ai/providers/openrouter', expect.objectContaining({ method: 'delete' }));
});

test('AI-B03: a model that failed its test says so before it is opened', () => {
    const base = makeOverview();
    const [text, ...others] = base.slots;
    show(makeOverview({ slots: [{ ...text, last_test_ok: false, last_test_error: 'model_not_found' }, ...others] }));
    expect(within(screen.getByRole('region', { name: 'Writing' })).getByRole('status').textContent).not.toBe('');
});

test('AI-B03: trouble with a backup is not laid on the main model', () => {
    const base = makeOverview();
    const [text, , ...others] = base.slots;
    const backup = { ...text, slot: 'text_fallback' as const, last_test_ok: false, last_test_error: 'auth' };
    show(makeOverview({ slots: [text, backup, ...others] }), makeSettings({ 'ai.failover_enabled': true }));
    const writing = within(screen.getByRole('region', { name: 'Writing' }));
    const said = writing.getByRole('status').textContent ?? '';
    expect(said).toMatch(/^Backup model: ./);

    open(/Change the model for Writing/);
    const problem = said.replace('Backup model: ', '');
    expect(within(writing.getByRole('group', { name: 'Backup model' })).getByText(problem)).toBeTruthy();
    expect(within(writing.getByRole('group', { name: 'Main model' })).queryByText(problem)).toBeNull();
});
