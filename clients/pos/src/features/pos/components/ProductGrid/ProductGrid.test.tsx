import React from 'react';
import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, render, screen } from '@testing-library/react';
import type { MenuItem } from '@voxire/voxie/pos/menu_item/v1/types';
import { switchLanguage } from '../../../../test/i18n';
import ProductGrid from './index';

function makeProduct(overrides: Partial<MenuItem> = {}): MenuItem {
  return {
    id: '1',
    ownerId: '1',
    categoryId: '1',
    name: 'Butter Croissant',
    sku: 'CRO-1',
    salePrice: 3.5,
    isActive: true,
    createdAt: '',
    updatedAt: '',
    imageUrl: '',
    category: 'Bakery',
    barcode: '',
    description: '',
    taxRate: 0,
    trackInventory: true,
    allowBackorder: false,
    stock: 4,
    ...overrides,
  };
}

const croissantTile = () => screen.getByRole('button', { name: /Butter Croissant/ });

describe('ProductGrid stock badge', () => {
  afterEach(() => {
    cleanup();
  });

  it('shows the count for stock on hand', () => {
    render(<ProductGrid products={[makeProduct()]} categories={['Bakery']} />);

    expect(screen.getByText('4 in stock')).toBeTruthy();
    expect(croissantTile().hasAttribute('disabled')).toBe(false);
  });

  it('shows an oversold product as oversold and out of stock, never as a negative count', () => {
    render(<ProductGrid products={[makeProduct({ stock: -2 })]} categories={['Bakery']} />);

    expect(screen.getByText('Oversold by 2')).toBeTruthy();
    expect(screen.getByText('Out of stock')).toBeTruthy();
    expect(screen.queryByText(/-2/)).toBeNull();
    expect(croissantTile().hasAttribute('disabled')).toBe(true);
  });

  it('keeps an oversold backorder product sellable', () => {
    render(
      <ProductGrid
        products={[makeProduct({ stock: -2, allowBackorder: true })]}
        categories={['Bakery']}
      />
    );

    expect(screen.getByText('Oversold by 2')).toBeTruthy();
    expect(screen.queryByText('Out of stock')).toBeNull();
    expect(croissantTile().hasAttribute('disabled')).toBe(false);
  });

  it('translates the oversold badge into Arabic and French', async () => {
    await switchLanguage('ar');
    render(<ProductGrid products={[makeProduct({ stock: -2 })]} categories={['Bakery']} />);
    expect(screen.getByText('بيع زائد: ⁨2⁩')).toBeTruthy();
    cleanup();

    await switchLanguage('fr');
    render(<ProductGrid products={[makeProduct({ stock: -2 })]} categories={['Bakery']} />);
    expect(screen.getByText('Survendu de 2')).toBeTruthy();
  });
});
