import { Head } from '@inertiajs/react';
import { useId } from 'react';
import { useTranslations } from 'use-intl';

import { Checkbox } from '@/components/Checkbox';
import { RecordSection } from '@/components/RecordSection';
import { adminLayout } from '@/layouts/AdminLayout';

import { useSaveSetting, type Save } from './setting-controls';
import { panel, settingOf, type Setting } from './types';

type Props = { settings: Setting[]; address: string; connections: number };

// MCP-B22: whether members can connect Claude, and whether a connection may change records.
export default function Connector(props: Props) {
    const t = useTranslations('admin');
    const { save, pending, refusal } = useSaveSetting();

    return (
        <>
            <Head title={t('connector')} />
            <div className="grid max-w-3xl gap-2">
                {refusal}
                <ConnectorSettings {...props} save={save} disabled={pending} />
            </div>
        </>
    );
}

Connector.layout = adminLayout;

export function ConnectorSettings({
    settings,
    address,
    connections,
    save,
    disabled,
}: Props & { save: Save; disabled: boolean }) {
    const t = useTranslations('admin');
    const enabled = settingOf(settings, 'mcp.enabled').value === true;
    const readOnly = settingOf(settings, 'mcp.read_only').value === true;

    return (
        <RecordSection title={t('connectorAccess')}>
            <div className={`${panel} divide-y divide-text/[0.06]`}>
                <Switch
                    label={t('connectorEnabled')}
                    hint={t('connectorEnabledHelp')}
                    checked={enabled}
                    disabled={disabled}
                    onChange={(value) => save({ key: 'mcp.enabled', value })}
                />
                {enabled && (
                    <Switch
                        label={t('connectorReadOnly')}
                        hint={t('connectorReadOnlyHelp')}
                        checked={readOnly}
                        disabled={disabled}
                        onChange={(value) => save({ key: 'mcp.read_only', value })}
                    />
                )}
            </div>
            {enabled && (
                <p className="px-1 text-xs leading-relaxed text-text-muted">
                    {t('connectorAddress')}{' '}
                    <bdi dir="ltr" className="font-mono text-text select-all">
                        {address}
                    </bdi>
                </p>
            )}
            <p className="px-1 text-xs leading-relaxed text-text-muted">
                {t('connectorConnections', { count: connections })}
            </p>
        </RecordSection>
    );
}

function Switch({
    label,
    hint,
    checked,
    disabled,
    onChange,
}: {
    label: string;
    hint: string;
    checked: boolean;
    disabled: boolean;
    onChange: (checked: boolean) => void;
}) {
    const hintId = useId();

    return (
        <div className="flex items-center justify-between gap-6 px-4 py-4">
            <div className="grid gap-1">
                <span className="text-nav font-medium text-text">{label}</span>
                <span id={hintId} className="text-sm leading-relaxed text-text-muted">
                    {hint}
                </span>
            </div>
            <Checkbox
                aria-label={label}
                aria-describedby={hintId}
                checked={checked}
                disabled={disabled}
                onCheckedChange={onChange}
            />
        </div>
    );
}
