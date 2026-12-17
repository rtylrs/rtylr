import path from 'node:path';
import { render, screen } from '@testing-library/react';
import { beforeAll, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../../test/i18nTestInstance';

vi.mock('../data/queries', () => ({
  usePipelines: () => ({ data: [] }),
  useConvertLead: () => ({ mutate: vi.fn(), isPending: false }),
  useUpdateLead: () => ({ mutate: vi.fn(), isPending: false }),
}));
vi.mock('./common', () => ({ RepPicker: () => null }));

import { ConvertLeadModal } from './LeadModals';

beforeAll(() => initTestI18nFrom(path.resolve(__dirname, '../../../locales')));

const open = (contact: { email?: string; phone?: string }) =>
  render(
    <ConvertLeadModal
      lead={{ id: '1', firstName: 'Rana', ...contact }}
      open
      onClose={vi.fn()}
      onConverted={vi.fn()}
    />
  );

describe('what converting a lead promises', () => {
  it.each([{ email: 'rana@example.test' }, { phone: '+961 1 000 000' }])(
    'promises a customer with %o',
    (contact) => {
      open(contact);
      expect(screen.getByText(/The person becomes a customer/)).toBeInTheDocument();
    }
  );

  it.each([{}, { email: '', phone: ' ' }])('says no customer is made with %o', (contact) => {
    open(contact);
    expect(screen.getByText(/has no email or phone number/)).toBeInTheDocument();
    expect(screen.queryByText(/The person becomes a customer/)).toBeNull();
  });
});
