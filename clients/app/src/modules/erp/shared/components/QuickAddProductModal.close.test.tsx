import { useState } from 'react';
import path from 'node:path';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../test/i18nTestInstance';
import QuickAddProductModal from './QuickAddProductModal';
import type { Product } from '../../features/products/useProducts';

const mocks = vi.hoisted(() => ({
  emptyAttributes: [] as unknown[],
  fullProduct: undefined as unknown,
  createMutate: vi.fn(),
  updateMutate: vi.fn(),
  uploadAsset: vi.fn(),
}));

vi.mock('../../features/products/useProducts', () => ({
  useProductFull: () => ({ data: mocks.fullProduct }),
  useProductAttributes: () => ({ data: mocks.emptyAttributes }),
  useCreateProduct: () => ({ mutate: mocks.createMutate, isPending: false }),
  useUpdateProduct: () => ({ mutate: mocks.updateMutate, isPending: false }),
}));
vi.mock('../../features/categories/useCategories', () => ({
  useCategories: () => ({ data: [{ id: '4', name: 'Drinks' }] }),
}));
vi.mock('../../features/suppliers/useSuppliers', () => ({
  useSuppliers: () => ({ data: { suppliers: [] } }),
}));
vi.mock('../../features/brands/useBrands', () => ({ useBrands: () => ({ data: [] }) }));
vi.mock('../../features/warehouses/useWarehouses', () => ({
  useWarehouses: () => ({ data: [], isLoading: false }),
}));
vi.mock('../hooks/queries/useErpSettings', () => ({ useErpSettings: () => ({ data: {} }) }));
vi.mock('@voxire/api', () => ({ uploadAsset: mocks.uploadAsset }));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn() } }));

const product: Product = {
  id: '1',
  name: 'Whole milk',
  sku: 'MLK-1',
  description: 'From the list',
};

const onClose = vi.fn();

function Page({ editing }: { editing?: Product }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button onClick={() => setOpen(true)}>Add product</button>
      <QuickAddProductModal
        open={open}
        onClose={() => {
          onClose();
          setOpen(false);
        }}
        editing={editing}
      />
    </>
  );
}

const openModal = async (editing?: Product): Promise<void> => {
  render(<Page editing={editing} />);
  await userEvent.click(screen.getByRole('button', { name: 'Add product' }));
};
const modal = () => screen.queryByTestId('quick-add-product-modal');
const backdrop = () => screen.getByTestId('quick-add-product-modal');
const question = () => screen.queryByRole('dialog', { name: 'Discard what you typed?' });
const closeButton = () => screen.getByRole('button', { name: 'Close', hidden: true });

const pressAndRelease = (from: Element, to: Element): void => {
  fireEvent.mouseDown(from);
  fireEvent.mouseUp(to);
  // The browser sends the click to the nearest element that holds both ends.
  fireEvent.click(from === to ? from : backdrop());
};

beforeEach(async () => {
  vi.clearAllMocks();
  mocks.fullProduct = undefined;
  await initTestI18nFrom(path.resolve(__dirname, '../../locales'), 'en', [
    path.resolve(__dirname, '../../../../locales'),
  ]);
});

describe('closing the New Product dialog', () => {
  it('starts in the name field, so typing right away keeps the dialog open', async () => {
    await openModal();
    expect(screen.getByTestId('qap-name')).toHaveFocus();
    await userEvent.keyboard('Oat milk');
    expect(screen.getByTestId('qap-name')).toHaveValue('Oat milk');
    expect(onClose).not.toHaveBeenCalled();
  });

  it('stays open when a selection is dragged past its edge', async () => {
    await openModal();
    pressAndRelease(screen.getByTestId('qap-name'), backdrop());
    expect(modal()).toBeInTheDocument();
    pressAndRelease(backdrop(), screen.getByTestId('qap-name'));
    expect(modal()).toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
  });

  const waysToClose: [string, () => void | Promise<void>][] = [
    ['Escape', () => userEvent.keyboard('{Escape}')],
    ['the X', () => userEvent.click(closeButton())],
    ['a click outside', () => pressAndRelease(backdrop(), backdrop())],
  ];

  it.each(waysToClose)('%s closes at once while nothing was typed', async (_name, close) => {
    await openModal();
    await close();
    expect(question()).toBeNull();
    expect(onClose).toHaveBeenCalledOnce();
  });

  it.each(waysToClose)('%s asks before it throws away what was typed', async (_name, close) => {
    await openModal();
    await userEvent.type(screen.getByTestId('qap-name'), 'Oat milk');
    await close();
    expect(question()).toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();

    await userEvent.click(screen.getByRole('button', { name: 'Keep editing' }));
    await waitFor(() => expect(question()).toBeNull());
    expect(screen.getByTestId('qap-name')).toHaveValue('Oat milk');

    await close();
    await userEvent.click(screen.getByRole('button', { name: 'Discard' }));
    await waitFor(() => expect(modal()).toBeNull());
    expect(onClose).toHaveBeenCalledOnce();
  });

  it('Escape on the question goes back to the form', async () => {
    await openModal();
    await userEvent.type(screen.getByTestId('qap-name'), 'Oat milk');
    await userEvent.keyboard('{Escape}');
    expect(question()).toBeInTheDocument();
    await userEvent.keyboard('{Escape}');
    await waitFor(() => expect(question()).toBeNull());
    expect(screen.getByTestId('qap-name')).toHaveValue('Oat milk');
    expect(onClose).not.toHaveBeenCalled();
  });

  it('counts a picked category as input', async () => {
    await openModal();
    await userEvent.selectOptions(screen.getByTestId('qap-category'), '4');
    await userEvent.keyboard('{Escape}');
    expect(question()).toBeInTheDocument();
  });

  it.each([
    [
      'Discard',
      async () => {
        await userEvent.keyboard('{Escape}');
        await userEvent.click(screen.getByRole('button', { name: 'Discard' }));
      },
    ],
    ['Cancel', () => userEvent.click(screen.getByRole('button', { name: 'Cancel' }))],
  ])('opens empty again after %s', async (_name, leave) => {
    await openModal();
    await userEvent.type(screen.getByTestId('qap-name'), 'Oat milk');
    await userEvent.selectOptions(screen.getByLabelText('Country of origin'), 'Ethiopia (ET)');
    await userEvent.type(screen.getByLabelText('Cost price'), '5');
    await userEvent.type(screen.getByLabelText('Sale price'), '8');
    await leave();
    await waitFor(() => expect(modal()).toBeNull());

    await userEvent.click(screen.getByRole('button', { name: 'Add product' }));
    expect(screen.getByTestId('qap-name')).toHaveValue('');
    expect(screen.getByLabelText('Country of origin')).toHaveValue('');
    expect(screen.getByLabelText('Cost price')).toHaveValue(null);
    expect(screen.getByLabelText('Sale price')).toHaveValue(null);
    await userEvent.keyboard('{Escape}');
    expect(question()).toBeNull();
    expect(modal()).toBeNull();
  });

  it('goes back to the saved product after a discarded edit', async () => {
    mocks.fullProduct = { ...product, description: 'The full text', taxRate: 11 };
    await openModal(product);
    await userEvent.clear(screen.getByTestId('qap-name'));
    await userEvent.type(screen.getByTestId('qap-name'), 'Wrong name');
    await userEvent.keyboard('{Escape}');
    await userEvent.click(screen.getByRole('button', { name: 'Discard' }));
    await waitFor(() => expect(modal()).toBeNull());

    await userEvent.click(screen.getByRole('button', { name: 'Add product' }));
    expect(screen.getByTestId('qap-name')).toHaveValue('Whole milk');
    expect(screen.getByDisplayValue('The full text')).toBeInTheDocument();
    expect(screen.getByDisplayValue('11')).toBeInTheDocument();
  });

  it('does not ask after a save', async () => {
    mocks.createMutate.mockImplementation((_input, options: { onSuccess: () => void }) =>
      options.onSuccess()
    );
    await openModal();
    await userEvent.type(screen.getByTestId('qap-name'), 'Oat milk');
    await userEvent.type(screen.getByTestId('qap-sku'), 'OAT-1');
    await userEvent.click(screen.getByTestId('qap-submit'));
    expect(modal()).toBeNull();

    await userEvent.click(screen.getByRole('button', { name: 'Add product' }));
    await userEvent.keyboard('{Escape}');
    expect(question()).toBeNull();
    expect(modal()).toBeNull();
  });

  it('drops a picture that arrives after the form was discarded', async () => {
    let arrive: (asset: { url: string }) => void = () => undefined;
    mocks.uploadAsset.mockReturnValue(new Promise((resolve) => (arrive = resolve)));
    await openModal();
    const picker = document.querySelector<HTMLInputElement>('input[type="file"]');
    if (!picker) throw new Error('no file input');
    await userEvent.upload(picker, new File(['x'], 'milk.png', { type: 'image/png' }));
    await userEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await act(async () => arrive({ url: 'https://cdn.example.test/milk.png' }));

    await userEvent.click(screen.getByRole('button', { name: 'Add product' }));
    expect(screen.queryByDisplayValue('https://cdn.example.test/milk.png')).toBeNull();
    expect(document.querySelector('img')).toBeNull();
  });

  it('leaves a newly opened form alone when an earlier save finishes', async () => {
    mocks.createMutate.mockImplementation(() => undefined);
    await openModal();
    await userEvent.type(screen.getByTestId('qap-name'), 'Oat milk');
    await userEvent.type(screen.getByTestId('qap-sku'), 'OAT-1');
    await userEvent.selectOptions(screen.getByTestId('qap-category'), 'Drinks');
    await userEvent.click(screen.getByTestId('qap-submit'));
    const [, callbacks] = mocks.createMutate.mock.lastCall as [unknown, { onSuccess: () => void }];
    await userEvent.click(screen.getByRole('button', { name: 'Cancel' }));

    await userEvent.click(screen.getByRole('button', { name: 'Add product' }));
    await userEvent.type(screen.getByTestId('qap-name'), 'Rice milk');
    act(() => callbacks.onSuccess());
    expect(screen.getByTestId('qap-name')).toHaveValue('Rice milk');
  });
});

it('keeps filled prices labelled and submits the selected country code', async () => {
  await openModal();
  await userEvent.type(screen.getByTestId('qap-name'), 'Coffee');
  await userEvent.type(screen.getByTestId('qap-sku'), 'CF-1');
  await userEvent.type(screen.getByLabelText('Cost price'), '5');
  await userEvent.type(screen.getByLabelText('Sale price'), '8');
  expect(screen.getByText('Cost price')).toBeVisible();
  expect(screen.getByText('Sale price')).toBeVisible();
  await userEvent.selectOptions(screen.getByLabelText('Country of origin'), 'Ethiopia (ET)');
  await userEvent.click(screen.getByTestId('qap-submit'));
  expect(mocks.createMutate.mock.calls[0]?.[0]).toMatchObject({
    countryOfOrigin: 'ET',
    costPrice: 5,
    salePrice: 8,
  });
});
