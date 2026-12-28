import { createElement } from 'react';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { cleanup, render, screen } from '@testing-library/react';
import { GuideProvider, type GuideContextValue } from '@voxire/guide';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { initTestI18nFrom } from '../../../../test/i18nTestInstance';
import { Label, type LabelProps } from './label';

const currentDir = dirname(fileURLToPath(import.meta.url));
const source = readFileSync(join(currentDir, 'label.tsx'), 'utf8');

const guide: GuideContextValue = {
  enabled: true,
  dismissed: new Set(),
  revealAll: false,
  language: 'en',
  dismiss: () => {},
  restore: () => {},
  load: async () => ({
    'hub.account.full-name': { title: 'Full name', summary: 'Your name.', body: 'Your name.' },
  }),
};

function renderField(props: LabelProps) {
  render(
    createElement(
      GuideProvider,
      { value: guide, children: null },
      createElement(Label, { htmlFor: 'name', ...props }, 'Full name'),
      createElement('input', { id: 'name' })
    )
  );
}

beforeAll(() => initTestI18nFrom(join(currentDir, '../../../locales')));
afterEach(cleanup);

describe('dash label spacing', () => {
  it('includes bottom spacing so labels do not crowd inputs', () => {
    expect(source).toContain('mb-1.5');
  });
});

describe('dash label guide marker', () => {
  it('renders a help marker beside the label when guide is set, and none when it is not', async () => {
    renderField({ guide: 'hub.account.full-name' });
    const marker = await screen.findByRole('button', { name: 'Help: Full name' });
    expect(marker.closest('label')).toBeNull();
    expect(screen.getByLabelText('Full name')).toBe(screen.getByRole('textbox'));

    cleanup();
    renderField({});
    expect(screen.getByLabelText('Full name')).toBeInTheDocument();
    expect(screen.queryByRole('button')).not.toBeInTheDocument();
  });
});

it('preserves plain label markup when a topic is unavailable', () => {
  const view = render(createElement(Label, {}, 'Name'));
  const plain = view.container.innerHTML;
  view.rerender(createElement(Label, { guide: 'hub.account' }, 'Name'));
  expect(view.container.innerHTML).toBe(plain);
});
