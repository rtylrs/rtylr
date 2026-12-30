import path from 'node:path';
import { fireEvent, render, screen } from '@testing-library/react';
import i18n from 'i18next';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../test/i18nTestInstance';
import PurchaseOrderLinesEditor from './PurchaseOrderLinesEditor';

const mocks = vi.hoisted(() => ({ replace: vi.fn() }));
vi.mock('./usePurchaseOrders', () => ({
  useReplacePurchaseOrderItems: () => ({ mutate: mocks.replace, isPending: false }),
}));

describe.each(['en', 'ar', 'fr'])('numbers of a purchase order line in %s', (language) => {
  const quantity = () => screen.getByRole('textbox', { name: i18n.t('erpCommon.qtyShort') });
  const cost = () => screen.getByRole('textbox', { name: i18n.t('erp.purchasing.cost') });
  const type = (field: HTMLElement, value: string) =>
    fireEvent.change(field, { target: { value } });
  const save = () =>
    fireEvent.click(screen.getByRole('button', { name: i18n.t('erp.purchasing.detail.editSave') }));
  const sent = () => mocks.replace.mock.calls[0]?.[0].body.items;

  beforeEach(async () => {
    vi.clearAllMocks();
    await initTestI18nFrom(path.resolve(__dirname, '../../locales'), language, [
      path.resolve(__dirname, '../../../../locales'),
    ]);
    render(
      <PurchaseOrderLinesEditor
        order={{ id: '5', items: [{ productId: '4', quantityOrdered: 2.5, unitCost: 1234.5 }] }}
        products={[{ id: '4', name: 'Milk' }]}
        onClose={() => undefined}
      />
    );
  });

  it.each([
    ['0,125', '8,50', 0.125, 8.5],
    ['1.500,5', '1.500,50', 1500.5, 1500.5],
    ['٢٫٥', '١٢٫٥٠', 2.5, 12.5],
  ])('sends %s at %s as typed', (typedQuantity, typedCost, quantityOrdered, unitCost) => {
    type(quantity(), typedQuantity);
    type(cost(), typedCost);
    expect(cost()).toHaveValue(typedCost);
    save();
    expect(sent()).toEqual([{ productId: '4', quantityOrdered, unitCost }]);
  });

  it('sends a line nobody changed as it was', () => {
    expect(cost()).toHaveValue('1234.5');
    save();
    expect(sent()).toEqual([{ productId: '4', quantityOrdered: 2.5, unitCost: 1234.5 }]);
  });

  it('goes to a number that cannot be read and says why', () => {
    type(quantity(), '2k');
    type(cost(), '1.500');
    save();
    expect(mocks.replace).not.toHaveBeenCalled();
    expect(quantity()).toHaveFocus();
    expect(quantity()).toHaveAccessibleDescription(i18n.t('common.typedNumber.threeDecimals'));
    expect(cost()).toHaveAccessibleDescription(i18n.t('common.typedNumber.twoDecimals'));
  });

  it('reads 1,500 as thousands, or asks where it reads two ways', () => {
    type(cost(), '1,500');
    save();
    if (language === 'fr') {
      expect(mocks.replace).not.toHaveBeenCalled();
      expect(cost()).toHaveAccessibleDescription(i18n.t('common.typedNumber.twoWays'));
    } else expect(sent()).toEqual([{ productId: '4', quantityOrdered: 2.5, unitCost: 1500 }]);
  });
});
