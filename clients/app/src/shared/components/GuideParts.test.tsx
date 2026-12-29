import path from 'node:path';
import { fireEvent, render, screen, cleanup } from '@testing-library/react';
import { GuideProvider, type GuideContextValue, type GuideTopicId } from '@voxire/guide';
import { afterEach, beforeAll, it, expect } from 'vitest';
import { initTestI18nFrom } from '../../../test/i18nTestInstance';
import { PageHeader } from './dash/PageHeader';
import Finance from '../../modules/finance/shared/components/PageHeader';
import Operations from '../../modules/erp/shared/components/PageHeader';
import { PageHeader as CRM, Input, Textarea, Select } from '../../modules/crm/shared/components/ui';
import { Label } from '../../modules/hr/shared/components/ui';

beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../../locales')));
afterEach(cleanup);
const value: GuideContextValue = {
  enabled: true,
  dismissed: new Set(),
  revealAll: false,
  language: 'en',
  dismiss: () => {},
  restore: () => {},
};
const parts = [
  ...[PageHeader, Finance, Operations, CRM].map((Header) => (guide?: GuideTopicId) => (
    <Header title="Example" guide={guide} />
  )),
  (guide?: GuideTopicId) => <Label guide={guide}>Example</Label>,
  (guide?: GuideTopicId) => <Input label="Example" guide={guide} />,
  (guide?: GuideTopicId) => <Textarea label="Example" guide={guide} />,
  (guide?: GuideTopicId) => <Select label="Example" guide={guide} />,
];
it.each(parts)('keeps the marker outside the title or label for part %#', async (part) => {
  const view = render(part());
  const plain = view.container.innerHTML;
  view.rerender(part('hub.account.email'));
  expect(view.container.innerHTML).toBe(plain);
  view.rerender(<GuideProvider value={value}>{part('hub.account.email')}</GuideProvider>);
  const marker = await screen.findByRole('button', { name: 'Help: Email' });
  expect(marker.closest('label,h1,h2')).toBeNull();
  const field = view.container.querySelector('input,textarea,select');
  if (field) expect(screen.getByLabelText('Example')).toBe(field);
});

it('keeps CRM edits and focus while guide preferences arrive', async () => {
  const page = (enabled: boolean) => (
    <GuideProvider value={{ ...value, enabled }}>
      <Input guide="hub.account.email" label="Example" />
    </GuideProvider>
  );
  const view = render(page(false));
  const field = screen.getByRole('textbox');
  field.focus();
  fireEvent.change(field, { target: { value: 'In progress' } });
  view.rerender(page(true));
  await screen.findByRole('button', { name: 'Help: Email' });
  expect(screen.getByRole('textbox')).toHaveFocus();
  expect(screen.getByRole('textbox')).toHaveValue('In progress');
});
