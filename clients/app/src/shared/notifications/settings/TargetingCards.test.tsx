// @vitest-environment happy-dom
import React from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';

const client = vi.hoisted(() => ({
  getNotificationKeywords: vi.fn(),
  setNotificationKeywords: vi.fn(),
  getImportantPeople: vi.fn(),
  setImportantPeople: vi.fn(),
}));
const toastError = vi.hoisted(() => vi.fn());

vi.mock('../../lib/clients', () => ({ notificationClient: client }));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: toastError } }));
vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, values?: Record<string, unknown>) =>
      values ? `${key} ${JSON.stringify(values)}` : key,
  }),
}));

import { ImportantPeopleCard, KeywordsCard } from './TargetingCards';

const renderWith = (node: React.ReactNode) => {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(<QueryClientProvider client={queryClient}>{node}</QueryClientProvider>);
};

const input = () => screen.getByRole('textbox');
const add = (value: string) => {
  fireEvent.change(input(), { target: { value } });
  fireEvent.click(screen.getByRole('button', { name: 'notifications.settings.keywords.add' }));
};

beforeEach(() => {
  vi.clearAllMocks();
  client.getNotificationKeywords.mockResolvedValue({ keywords: ['launch'] });
  client.setNotificationKeywords.mockImplementation(async ({ keywords }) => ({ keywords }));
  client.getImportantPeople.mockResolvedValue({
    userIds: ['7'],
    people: [
      { userId: '7', name: 'Rana Saad' },
      { userId: '8', name: 'Karim Nassar' },
    ],
  });
  client.setImportantPeople.mockImplementation(async ({ userIds }) => ({
    userIds,
    people: [
      { userId: '7', name: 'Rana Saad' },
      { userId: '8', name: 'Karim Nassar' },
    ],
  }));
});

describe('KeywordsCard', () => {
  it('adds a keyword with its spaces tidied and keeps the ones already set', async () => {
    renderWith(<KeywordsCard />);
    await screen.findByText('launch');

    add('  release   notes ');

    await waitFor(() =>
      expect(client.setNotificationKeywords).toHaveBeenCalledWith({
        keywords: ['launch', 'release notes'],
      })
    );
    expect(await screen.findByText('release notes')).toBeInTheDocument();
    expect(input()).toHaveValue('');
  });

  it('explains a keyword it will not save, without calling the server', async () => {
    renderWith(<KeywordsCard />);
    await screen.findByText('launch');

    add('a');
    expect(screen.getByText('notifications.settings.keywords.tooShort')).toBeInTheDocument();
    expect(input()).toHaveAttribute('aria-invalid', 'true');

    add('LAUNCH');
    expect(screen.getByText('notifications.settings.keywords.duplicate')).toBeInTheDocument();

    // The field stops at 60 characters, so a longer keyword cannot be typed.
    expect(input()).toHaveAttribute('maxLength', '60');

    expect(client.setNotificationKeywords).not.toHaveBeenCalled();
  });

  it('stops at the limit', async () => {
    client.getNotificationKeywords.mockResolvedValue({
      keywords: Array.from({ length: 20 }, (_, i) => `word${i}`),
    });
    renderWith(<KeywordsCard />);
    await screen.findByText('word0');

    add('one more');

    expect(screen.getByText(/notifications\.settings\.keywords\.limit/)).toBeInTheDocument();
    expect(client.setNotificationKeywords).not.toHaveBeenCalled();
  });

  it('removes a keyword, and puts it back when the save fails', async () => {
    let reject: (reason: Error) => void = () => undefined;
    client.setNotificationKeywords.mockReturnValue(
      new Promise((_resolve, rej) => {
        reject = rej;
      })
    );
    renderWith(<KeywordsCard />);
    await screen.findByText('launch');

    fireEvent.click(
      screen.getByRole('button', { name: /notifications\.settings\.keywords\.remove/ })
    );
    await waitFor(() => expect(screen.queryByText('launch')).not.toBeInTheDocument());

    await act(async () => reject(new Error('offline')));

    expect(await screen.findByText('launch')).toBeInTheDocument();
    expect(toastError).toHaveBeenCalledWith('notifications.settings.saveFailed');
  });
});

describe('ImportantPeopleCard', () => {
  it('lists the chosen people and offers only the others', async () => {
    renderWith(<ImportantPeopleCard />);
    const list = await screen.findByRole('list', {
      name: 'notifications.settings.important.title',
    });
    expect(within(list).getByText('Rana Saad')).toBeInTheDocument();

    const select = screen.getByRole('combobox');
    const options = within(select)
      .getAllByRole('option')
      .map((o) => o.textContent);
    expect(options).toEqual(['notifications.settings.important.add', 'Karim Nassar']);

    fireEvent.change(select, { target: { value: '8' } });
    await waitFor(() =>
      expect(client.setImportantPeople).toHaveBeenCalledWith({ userIds: ['7', '8'] })
    );
    expect(await within(list).findByText('Karim Nassar')).toBeInTheDocument();
  });

  it('removes a person', async () => {
    renderWith(<ImportantPeopleCard />);
    await screen.findByText('Rana Saad');

    fireEvent.click(
      screen.getByRole('button', { name: /notifications\.settings\.important\.remove/ })
    );

    await waitFor(() => expect(client.setImportantPeople).toHaveBeenCalledWith({ userIds: [] }));
    expect(await screen.findByText('notifications.settings.important.none')).toBeInTheDocument();
  });

  it('says when the list is full', async () => {
    const people = Array.from({ length: 21 }, (_, i) => ({ userId: String(i), name: `P${i}` }));
    client.getImportantPeople.mockResolvedValue({
      userIds: people.slice(0, 20).map((p) => p.userId),
      people,
    });
    renderWith(<ImportantPeopleCard />);
    await screen.findByText('P0');

    expect(screen.getByRole('combobox')).toBeDisabled();
    expect(screen.getByText(/notifications\.settings\.important\.limit/)).toBeInTheDocument();
  });
});
