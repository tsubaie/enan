import { render } from '@testing-library/react';
import type { ReactElement } from 'react';
import { IntlProvider } from 'use-intl';

import en from '../../lang/en.json';

/** Renders a component with the English catalog, as the shell provides it. */
export function renderWithMessages(ui: ReactElement) {
    return render(
        <IntlProvider locale="en" messages={en} timeZone="UTC">
            {ui}
        </IntlProvider>,
    );
}
