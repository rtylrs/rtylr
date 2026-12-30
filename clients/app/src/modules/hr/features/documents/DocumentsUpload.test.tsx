import React from 'react';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { createInstance } from 'i18next';
import { I18nextProvider } from 'react-i18next';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';
import ar from '../../locales/ar/hrDocuments.json';
import en from '../../locales/en/hrDocuments.json';
import fr from '../../locales/fr/hrDocuments.json';

const mocks = vi.hoisted(() => ({
  get: vi.fn(),
  add: vi.fn(),
  error: vi.fn(),
  uploadAsset: vi.fn(),
  effectiveAccess: undefined as unknown,
}));

vi.mock('../../shared/lib/clients', () => ({ hrTransport: { get: mocks.get } }));
vi.mock('@voxire/api', () => ({
  unwrap: (value: unknown) => value,
  getOneKitErrorMessage: () => '',
  uploadAsset: mocks.uploadAsset,
}));
vi.mock('../../../../shared/stores/userStore', () => ({
  useUserStore: { getState: () => ({ user: { effectiveAccess: mocks.effectiveAccess } }) },
}));
vi.mock('../../shared/hooks/useHrExtras', () => ({
  useDocuments: () => ({ data: [], isLoading: false, refetch: vi.fn() }),
  useExpiringDocuments: () => ({ data: [] }),
  useAddDocument: () => ({ mutate: mocks.add }),
  useDeleteDocument: () => ({ mutate: vi.fn() }),
}));
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: mocks.error } }));

import Documents from './Documents';

const texts = { ar, en, fr };
const file = new File(['x'], 'contract.pdf', { type: 'application/pdf' });

const open = async (lng: keyof typeof texts = 'en') => {
  const i18n = createInstance();
  await i18n.init({
    lng,
    resources: { [lng]: { hrCommon: { hrDocuments: texts[lng] } } },
    interpolation: { escapeValue: false },
  });
  const { container } = render(
    <I18nextProvider i18n={i18n}>
      <QueryClientProvider
        client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
      >
        <Documents />
      </QueryClientProvider>
    </I18nextProvider>
  );
  await screen.findByRole('option', { name: 'Maya Example' });
  const input = container.querySelector('input[type="file"]') as HTMLInputElement;
  const picker = vi.spyOn(input, 'click').mockImplementation(() => undefined);
  return { input, picker, box: input.parentElement as HTMLElement };
};

const choose = (name: string): void => {
  fireEvent.change(screen.getByLabelText('Employee'), { target: { value: name } });
};

describe('Documents, adding a file', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.effectiveAccess = createEffectiveAccess('hr', {
      permissions: ['hr:employees:view', 'hr:employees:manage'],
    });
    mocks.get.mockResolvedValue({
      employees: [{ id: '41', firstName: 'Maya', lastName: 'Example' }],
    });
    mocks.uploadAsset.mockResolvedValue({
      url: 'https://files.example.invalid/contract',
      size: 2048,
      mime: 'application/pdf',
    });
  });

  it('sends no file until a person is chosen', async () => {
    const { input, picker, box } = await open();

    fireEvent.click(box);
    fireEvent.keyDown(box, { key: 'Enter' });
    fireEvent.keyDown(box, { key: ' ' });
    fireEvent.drop(box, { dataTransfer: { files: [file] } });
    fireEvent.change(input, { target: { files: [file] } });

    expect(mocks.uploadAsset).not.toHaveBeenCalled();
    expect(picker).not.toHaveBeenCalled();
    expect(mocks.add).not.toHaveBeenCalled();
    expect(box).toHaveTextContent('Select an employee first');
    expect(box).toHaveAttribute('aria-disabled', 'true');
    expect(mocks.error).toHaveBeenCalledWith('Select an employee first');
  });

  it('sends the file once and saves it for the chosen person', async () => {
    const { box } = await open();
    choose('41');

    fireEvent.drop(box, { dataTransfer: { files: [file] } });

    await waitFor(() => expect(mocks.add).toHaveBeenCalledTimes(1));
    expect(mocks.uploadAsset).toHaveBeenCalledTimes(1);
    expect(mocks.uploadAsset).toHaveBeenCalledWith(file);
    expect(mocks.add.mock.calls[0][0]).toMatchObject({
      staffId: 41,
      staffName: 'Maya Example',
      type: 'Other',
    });
  });

  it('opens the file picker by click and by keyboard once a person is chosen', async () => {
    const { picker, box } = await open();
    choose('41');

    fireEvent.click(box);
    fireEvent.keyDown(box, { key: 'Enter' });
    fireEvent.keyDown(box, { key: ' ' });

    expect(picker).toHaveBeenCalledTimes(3);
    expect(mocks.error).not.toHaveBeenCalled();
  });

  it('closes again when the person is cleared', async () => {
    const { box } = await open();
    choose('41');
    expect(box).toHaveTextContent('Drag and drop file here');
    choose('0');

    fireEvent.drop(box, { dataTransfer: { files: [file] } });

    expect(mocks.uploadAsset).not.toHaveBeenCalled();
    expect(box).toHaveTextContent('Select an employee first');
  });

  it.each([
    ['ar', 'الموظف', 'اسحب الملف وأفلته هنا', 'أخرى', 'عرض عمل'],
    ['fr', 'Employé', 'Glissez-déposez un fichier ici', 'Autre', "Lettre d'offre"],
  ] as const)('shows the box and the types in %s', async (lng, person, here, other, offer) => {
    const { box } = await open(lng);
    fireEvent.change(screen.getByLabelText(person), { target: { value: '41' } });

    expect(box).toHaveTextContent(here);
    expect(box).not.toHaveTextContent('or click to browse');
    expect(screen.getByRole('option', { name: other })).toHaveValue('Other');
    expect(screen.getByRole('option', { name: offer })).toHaveValue('Offer Letter');
  });
});
