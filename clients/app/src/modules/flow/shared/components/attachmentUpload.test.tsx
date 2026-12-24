import React from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import i18next from 'i18next';
import { initTestI18n } from '../testing/i18n';

const api = vi.hoisted(() => {
  class UploadError extends Error {
    readonly statusCode: number;
    constructor(message: string, statusCode: number) {
      super(message);
      this.statusCode = statusCode;
    }
  }
  return { uploadAsset: vi.fn(), UploadError };
});
vi.mock('@voxire/api', () => ({ uploadAsset: api.uploadAsset, UploadError: api.UploadError }));
vi.mock('../hooks/queries/useSignedAssetUrl', () => ({
  useSignedAssetUrl: (url: string | null) => ({ url, loading: false }),
  useResolveAssetUrl: () => async (url: string) => url,
}));
vi.mock('../stores/flowStore', () => ({
  useFlowStore: (selector: (s: { members: [] }) => unknown) => selector({ members: [] }),
}));

import AttachmentUpload from './AttachmentUpload';

const UPLOADED = {
  id: '0f1e2d3c-4b5a-4678-9abc-def012345678',
  url: 'https://api.voxire.com/files/0f1e2d3c-4b5a-4678-9abc-def012345678',
  mime: 'image/png',
  size: 4,
};

function screenshot(name = 'Screenshot 2026-12-22 at 10.15.32.png'): File {
  return new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47])], name, { type: 'image/png' });
}

function addButton(): HTMLElement {
  return screen.getByRole('button', { name: 'Add attachment' });
}

beforeEach(async () => {
  await initTestI18n('en');
  await i18next.changeLanguage('en');
  api.uploadAsset.mockReset();
  api.uploadAsset.mockResolvedValue(UPLOADED);
});

describe('adding a screenshot to a task', () => {
  it('uploads a file dropped on the attachment area', async () => {
    // Dropping a screenshot here did nothing: the area had no drop handler, so
    // the file never reached the upload and nothing said why.
    const onAdd = vi.fn();
    render(<AttachmentUpload attachments={[]} onAdd={onAdd} />);
    const file = screenshot();

    fireEvent.dragOver(addButton(), { dataTransfer: { files: [file], types: ['Files'] } });
    fireEvent.drop(addButton(), { dataTransfer: { files: [file], types: ['Files'] } });

    await waitFor(() => expect(onAdd).toHaveBeenCalledTimes(1));
    expect(api.uploadAsset).toHaveBeenCalledWith(file);
    expect(onAdd).toHaveBeenCalledWith(file.name, UPLOADED.size, UPLOADED.mime, UPLOADED.url);
  });

  it('uploads a screenshot pasted while the task is open', async () => {
    const onAdd = vi.fn();
    render(<AttachmentUpload attachments={[]} onAdd={onAdd} />);
    const file = screenshot('image.png');

    fireEvent.paste(document.body, { clipboardData: { files: [file], types: ['Files'] } });

    await waitFor(() => expect(onAdd).toHaveBeenCalledTimes(1));
    expect(api.uploadAsset).toHaveBeenCalledWith(file);
  });

  it('attaches one paste to the view on top when a task page and drawer are both open', async () => {
    // A task page with the task drawer opened over it mounts two uploaders,
    // and one paste used to upload the file twice, once to each task.
    const onPage = vi.fn();
    const onDrawer = vi.fn();
    render(
      <>
        <AttachmentUpload attachments={[]} onAdd={onPage} />
        <AttachmentUpload attachments={[]} onAdd={onDrawer} />
      </>
    );
    const file = screenshot('image.png');

    fireEvent.paste(document.body, { clipboardData: { files: [file], types: ['Files'] } });

    await waitFor(() => expect(onDrawer).toHaveBeenCalledTimes(1));
    expect(api.uploadAsset).toHaveBeenCalledTimes(1);
    expect(onPage).not.toHaveBeenCalled();
  });

  it('hands pastes back to the page once the drawer closes', async () => {
    const onPage = vi.fn();
    const onDrawer = vi.fn();
    const { rerender } = render(
      <>
        <AttachmentUpload attachments={[]} onAdd={onPage} />
        <AttachmentUpload attachments={[]} onAdd={onDrawer} />
      </>
    );
    rerender(
      <>
        <AttachmentUpload attachments={[]} onAdd={onPage} />
      </>
    );

    fireEvent.paste(document.body, {
      clipboardData: { files: [screenshot('image.png')], types: ['Files'] },
    });

    await waitFor(() => expect(onPage).toHaveBeenCalledTimes(1));
    expect(onDrawer).not.toHaveBeenCalled();
  });

  it('leaves a paste alone while another modal is open over the task', () => {
    const onAdd = vi.fn();
    render(
      <>
        <AttachmentUpload attachments={[]} onAdd={onAdd} />
        <div role="dialog" aria-modal="true" aria-label="Quick create">
          <button type="button">Create</button>
        </div>
      </>
    );

    fireEvent.paste(screen.getByRole('button', { name: 'Create' }), {
      clipboardData: { files: [screenshot('image.png')], types: ['Files'] },
    });

    expect(api.uploadAsset).not.toHaveBeenCalled();
    expect(onAdd).not.toHaveBeenCalled();
  });

  it('still takes a paste while a non-modal banner is showing', async () => {
    // The cookie banner is a dialog too, but it does not cover the task.
    const onAdd = vi.fn();
    render(
      <>
        <AttachmentUpload attachments={[]} onAdd={onAdd} />
        <div role="dialog" aria-label="Cookie consent">
          <button type="button">Decline</button>
        </div>
      </>
    );

    fireEvent.paste(document.body, {
      clipboardData: { files: [screenshot('image.png')], types: ['Files'] },
    });

    await waitFor(() => expect(onAdd).toHaveBeenCalledTimes(1));
  });

  it('leaves pasted text in a text field alone', () => {
    // Office apps put a picture of the copied cells beside the text; pasting
    // into the description must not also attach that picture.
    const onAdd = vi.fn();
    render(
      <>
        <textarea aria-label="Description" />
        <AttachmentUpload attachments={[]} onAdd={onAdd} />
      </>
    );

    fireEvent.paste(screen.getByLabelText('Description'), {
      clipboardData: { files: [screenshot('image.png')], types: ['text/plain', 'Files'] },
    });

    expect(api.uploadAsset).not.toHaveBeenCalled();
  });

  it('ignores drops and pastes when the viewer cannot edit the task', () => {
    render(<AttachmentUpload attachments={[]} onAdd={vi.fn()} disabled />);
    const file = screenshot();

    fireEvent.drop(addButton(), { dataTransfer: { files: [file], types: ['Files'] } });
    fireEvent.paste(document.body, { clipboardData: { files: [file], types: ['Files'] } });

    expect(api.uploadAsset).not.toHaveBeenCalled();
  });
});

describe('when an attachment cannot be added', () => {
  async function dropAndReadError(): Promise<string> {
    fireEvent.drop(addButton(), { dataTransfer: { files: [screenshot()], types: ['Files'] } });
    return (await screen.findByRole('alert')).textContent ?? '';
  }

  it('says a file is too large in words, not the server text', async () => {
    api.uploadAsset.mockRejectedValue(new api.UploadError('request too large', 413));
    render(<AttachmentUpload attachments={[]} onAdd={vi.fn()} />);

    expect(await dropAndReadError()).toBe('This file is too large to attach.');
  });

  it('turns away a file over the upload limit before sending it', async () => {
    render(<AttachmentUpload attachments={[]} onAdd={vi.fn()} />);
    const huge = screenshot();
    Object.defineProperty(huge, 'size', { value: 101 * 1024 * 1024 });

    fireEvent.drop(addButton(), { dataTransfer: { files: [huge], types: ['Files'] } });

    expect((await screen.findByRole('alert')).textContent).toBe(
      'This file is too large to attach.'
    );
    expect(api.uploadAsset).not.toHaveBeenCalled();
  });

  it('says the connection failed when the request never reached the server', async () => {
    api.uploadAsset.mockRejectedValue(new TypeError('Failed to fetch'));
    render(<AttachmentUpload attachments={[]} onAdd={vi.fn()} />);

    expect(await dropAndReadError()).toBe(
      'Could not reach the server. Check your connection and try again.'
    );
  });

  it('says an image was blocked by the content check', async () => {
    api.uploadAsset.mockRejectedValue(new api.UploadError('image rejected by content policy', 422));
    render(<AttachmentUpload attachments={[]} onAdd={vi.fn()} />);

    expect(await dropAndReadError()).toBe('This image was blocked by the content check.');
  });

  it('says a file could not be read when the CDN cannot tell its type', async () => {
    // The CDN answers 415 for a file whose type it cannot read or does not keep.
    api.uploadAsset.mockRejectedValue(new api.UploadError('unsupported or unreadable file', 415));
    render(<AttachmentUpload attachments={[]} onAdd={vi.fn()} />);

    expect(await dropAndReadError()).toBe('This file could not be read. Try another file.');
  });

  it('keeps the general message for a storage failure on the CDN', async () => {
    api.uploadAsset.mockRejectedValue(new api.UploadError('upload failed', 500));
    render(<AttachmentUpload attachments={[]} onAdd={vi.fn()} />);

    expect(await dropAndReadError()).toBe('Failed to add attachment');
  });

  it('says uploads are unavailable when the server has no file storage', async () => {
    api.uploadAsset.mockRejectedValue(
      new api.UploadError('file uploads are not configured on this server', 501)
    );
    render(<AttachmentUpload attachments={[]} onAdd={vi.fn()} />);

    expect(await dropAndReadError()).toBe('File uploads are not available right now.');
  });

  it('asks the person to sign in again when the session has ended', async () => {
    api.uploadAsset.mockRejectedValue(new api.UploadError('unauthorized', 401));
    render(<AttachmentUpload attachments={[]} onAdd={vi.fn()} />);

    expect(await dropAndReadError()).toBe('Your session has ended. Sign in again to attach files.');
  });

  it('reports a failure to save the uploaded file on the task', async () => {
    const onAdd = vi.fn().mockRejectedValue(new Error('Failed to create attachment'));
    render(<AttachmentUpload attachments={[]} onAdd={onAdd} />);

    expect(await dropAndReadError()).toBe('Failed to add attachment');
  });

  it('rejects an empty file without sending it', async () => {
    render(<AttachmentUpload attachments={[]} onAdd={vi.fn()} />);
    const empty = new File([], 'empty.png', { type: 'image/png' });

    fireEvent.drop(addButton(), { dataTransfer: { files: [empty], types: ['Files'] } });

    expect((await screen.findByRole('alert')).textContent).toBe('This file is empty.');
    expect(api.uploadAsset).not.toHaveBeenCalled();
  });

  it('shows the error in Arabic and French as well', async () => {
    api.uploadAsset.mockRejectedValue(new api.UploadError('request too large', 413));
    await initTestI18n('ar');
    await i18next.changeLanguage('ar');
    const { unmount } = render(<AttachmentUpload attachments={[]} onAdd={vi.fn()} />);
    fireEvent.drop(screen.getAllByRole('button')[0], {
      dataTransfer: { files: [screenshot()], types: ['Files'] },
    });
    const arabic = (await screen.findByRole('alert')).textContent ?? '';
    unmount();

    await initTestI18n('fr');
    await i18next.changeLanguage('fr');
    render(<AttachmentUpload attachments={[]} onAdd={vi.fn()} />);
    fireEvent.drop(screen.getAllByRole('button')[0], {
      dataTransfer: { files: [screenshot()], types: ['Files'] },
    });
    const french = (await screen.findByRole('alert')).textContent ?? '';

    for (const text of [arabic, french]) {
      expect(text).not.toBe('');
      expect(text).not.toContain('attachmentErrors');
      expect(text).not.toBe('This file is too large to attach.');
    }
  });

  it('says when the attachment list could not be loaded', () => {
    render(<AttachmentUpload attachments={[]} onAdd={vi.fn()} loadFailed />);

    expect(screen.getByRole('alert').textContent).toBe('Attachments could not be loaded.');
  });
});
