import React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { renderHook } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const updateMenuItem = vi.hoisted(() => vi.fn());
vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  createOneKitClient: () => ({ updateMenuItem }),
}));

import { useUpdateMenuItem } from './useMenu';

function hook() {
  const client = new QueryClient();
  return renderHook(() => useUpdateMenuItem(), {
    wrapper: ({ children }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    ),
  }).result.current;
}

describe('useUpdateMenuItem', () => {
  beforeEach(() => {
    updateMenuItem.mockReset().mockResolvedValue({ message: '' });
  });

  // The server keeps every field that is not in the request.
  it('puts only the given fields in the request', async () => {
    await hook().mutateAsync({ id: '42', isActive: false });
    const request = updateMenuItem.mock.calls[0]![0];
    expect(request.id).toBe('42');
    expect(Object.keys(request.body)).toEqual(['isActive']);
  });

  it('passes zero, an empty text and no category on as they are', async () => {
    const body = { salePrice: 0, stock: 0, description: '', imageUrl: '', categoryId: '0' };
    await hook().mutateAsync({ id: '42', ...body });
    expect(updateMenuItem).toHaveBeenCalledWith({ id: '42', body });
  });
});
