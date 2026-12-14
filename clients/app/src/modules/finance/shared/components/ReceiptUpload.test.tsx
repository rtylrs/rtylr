// @vitest-environment happy-dom
import React from 'react';
import { render, waitFor, fireEvent, screen } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const { uploadAssetMock, signAssetUrlMock } = vi.hoisted(() => ({
  uploadAssetMock: vi.fn(),
  signAssetUrlMock: vi.fn(),
}));

vi.mock('@voxire/api', () => ({
  getOneKitErrorMessage: (_error: unknown, fallback: string) => fallback,
  uploadAsset: uploadAssetMock,
  signAssetUrl: signAssetUrlMock,
}));

vi.mock('@voxire/config', () => ({
  cdnImageUrl: (url: string) => url,
  getCdnBaseUrl: () => 'https://api.voxire.com',
}));

vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (key: string) => key }) }));

import ReceiptUpload from './ReceiptUpload';

const imageFile = (name: string): File => new File(['x'], name, { type: 'image/png' });
const BARE_CDN_FILE = 'https://api.voxire.com/files/0f1e2d3c-4b5a-4678-9abc-def012345678';
const LIVE_EXPIRES_AT = Math.floor(Date.now() / 1000) + 7200;
const SIGNED_CDN_FILE = `${BARE_CDN_FILE}?expires=${LIVE_EXPIRES_AT}&sig=valid`;

function renderWithQuery(ui: React.ReactElement) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(<QueryClientProvider client={client}>{ui}</QueryClientProvider>);
}

describe('ReceiptUpload', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    signAssetUrlMock.mockResolvedValue({ url: SIGNED_CDN_FILE, expiresAt: LIVE_EXPIRES_AT });
  });

  it('ignores a drop that arrives while an upload is still in flight', async () => {
    let resolveUpload: (value: { url: string }) => void = () => {};
    uploadAssetMock.mockReturnValueOnce(
      new Promise<{ url: string }>((resolve) => {
        resolveUpload = resolve;
      })
    );

    const onChange = vi.fn();
    const { container } = renderWithQuery(<ReceiptUpload value={null} onChange={onChange} />);
    const dropZone = container.firstElementChild as HTMLElement;

    fireEvent.drop(dropZone, { dataTransfer: { files: [imageFile('first.png')] } });
    fireEvent.drop(dropZone, { dataTransfer: { files: [imageFile('second.png')] } });

    expect(uploadAssetMock).toHaveBeenCalledTimes(1);
    expect(uploadAssetMock.mock.calls[0]?.[0]).toMatchObject({ name: 'first.png' });

    resolveUpload({ url: '/cdn/first.png' });
    await waitFor(() => expect(onChange).toHaveBeenCalledWith('/cdn/first.png'));
    expect(onChange).toHaveBeenCalledTimes(1);
  });

  it('signs a stored bare CDN receipt URL before rendering the image', async () => {
    renderWithQuery(<ReceiptUpload value={BARE_CDN_FILE} onChange={vi.fn()} />);

    const img = await screen.findByRole('img', { name: 'financeCommon.receipt' });
    expect(img).toHaveAttribute('src', SIGNED_CDN_FILE);
    expect(signAssetUrlMock).toHaveBeenCalledWith(
      '/files/0f1e2d3c-4b5a-4678-9abc-def012345678',
      expect.any(Object)
    );
  });

  it('uses an already-signed server receipt URL directly without re-signing', async () => {
    renderWithQuery(<ReceiptUpload value={SIGNED_CDN_FILE} onChange={vi.fn()} />);

    const img = await screen.findByRole('img', { name: 'financeCommon.receipt' });
    expect(img).toHaveAttribute('src', SIGNED_CDN_FILE);
    expect(signAssetUrlMock).not.toHaveBeenCalled();
  });

  it('shows an unavailable message when the receipt image fails to load', async () => {
    renderWithQuery(<ReceiptUpload value={SIGNED_CDN_FILE} onChange={vi.fn()} />);

    const img = await screen.findByRole('img', { name: 'financeCommon.receipt' });
    fireEvent.error(img);

    expect(await screen.findByText('financeExpenses.receiptUnavailable')).toBeInTheDocument();
  });
});
