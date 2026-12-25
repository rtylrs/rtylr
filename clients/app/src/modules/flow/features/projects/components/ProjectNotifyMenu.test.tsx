// @vitest-environment happy-dom
import React from 'react';
import fs from 'node:fs';
import path from 'node:path';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';

const client = vi.hoisted(() => ({
  listNotificationLevels: vi.fn(),
  setNotificationLevel: vi.fn(),
}));
const toast = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));

vi.mock('../../../../../shared/lib/clients', () => ({ notificationClient: client }));
vi.mock('sonner', () => ({ toast }));
vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, values?: { level?: string }) =>
      values?.level ? `${key}=${values.level}` : key,
  }),
}));

import ProjectNotifyMenu from './ProjectNotifyMenu';
import { LEVELS } from '../../../../../shared/hooks/queries/useNotificationTargeting';

const renderMenu = () => {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={queryClient}>
      <ProjectNotifyMenu projectId="12" />
    </QueryClientProvider>
  );
};

const trigger = () => screen.getByRole('button', { name: /flow\.notifyLevel\.button/ });

beforeEach(() => {
  vi.clearAllMocks();
  client.listNotificationLevels.mockResolvedValue({
    levels: [
      { app: 'flow', scopeType: 'project', scopeId: '12', level: 'mentions' },
      { app: 'flow', scopeType: 'project', scopeId: '99', level: 'mute' },
    ],
  });
  client.setNotificationLevel.mockResolvedValue({});
});

describe('ProjectNotifyMenu', () => {
  it('shows this project’s level and checks it in the menu', async () => {
    renderMenu();
    await waitFor(() =>
      expect(trigger()).toHaveAccessibleName(
        'flow.notifyLevel.button=flow.notifyLevel.mentions.title'
      )
    );

    fireEvent.click(trigger());

    const options = screen.getAllByRole('menuitemradio');
    expect(options).toHaveLength(4);
    const checked = options.filter((o) => o.getAttribute('aria-checked') === 'true');
    expect(checked).toHaveLength(1);
    expect(checked[0]).toHaveTextContent('flow.notifyLevel.mentions.title');
    // Focus starts on the current choice.
    expect(document.activeElement).toBe(checked[0]);
  });

  it('saves a new level for this project only', async () => {
    renderMenu();
    await waitFor(() => expect(trigger()).toHaveAccessibleName(/mentions/));
    fireEvent.click(trigger());

    client.listNotificationLevels.mockResolvedValue({
      levels: [{ app: 'flow', scopeType: 'project', scopeId: '12', level: 'mute' }],
    });
    fireEvent.click(screen.getByRole('menuitemradio', { name: /flow\.notifyLevel\.mute\.title/ }));

    await waitFor(() =>
      expect(client.setNotificationLevel).toHaveBeenCalledWith({
        app: 'flow',
        scopeType: 'project',
        scopeId: '12',
        level: 'mute',
      })
    );
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
    await waitFor(() =>
      expect(trigger()).toHaveAccessibleName('flow.notifyLevel.button=flow.notifyLevel.mute.title')
    );
    await waitFor(() => expect(toast.success).toHaveBeenCalledWith('flow.notifyLevel.saved.mute'));
  });

  it('moves with the arrow keys and closes on Escape, back on the bell', async () => {
    renderMenu();
    await waitFor(() => expect(trigger()).toHaveAccessibleName(/mentions/));
    fireEvent.keyDown(trigger(), { key: 'ArrowDown' });
    const menu = screen.getByRole('menu');
    const options = screen.getAllByRole('menuitemradio');

    fireEvent.keyDown(menu, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(options[3]);
    fireEvent.keyDown(menu, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(options[0]);
    fireEvent.keyDown(menu, { key: 'End' });
    expect(document.activeElement).toBe(options[3]);

    fireEvent.keyDown(menu, { key: 'Escape' });
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
    expect(document.activeElement).toBe(trigger());
    expect(client.setNotificationLevel).not.toHaveBeenCalled();
  });

  it('names the bell and the menu and says when the menu is open', async () => {
    renderMenu();
    await waitFor(() => expect(trigger()).toHaveAccessibleName(/mentions/));
    expect(trigger()).toHaveAttribute('aria-haspopup', 'menu');
    expect(trigger()).toHaveAttribute('aria-expanded', 'false');

    fireEvent.click(trigger());

    const menu = screen.getByRole('menu', { name: 'flow.notifyLevel.menu' });
    expect(trigger()).toHaveAttribute('aria-expanded', 'true');
    expect(trigger()).toHaveAttribute('aria-controls', menu.id);

    fireEvent.click(trigger());
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
    expect(trigger()).toHaveAttribute('aria-expanded', 'false');
  });

  it('goes back to the bell after a choice and when Tab leaves the menu', async () => {
    renderMenu();
    await waitFor(() => expect(trigger()).toHaveAccessibleName(/mentions/));

    fireEvent.click(trigger());
    fireEvent.click(screen.getByRole('menuitemradio', { name: /flow\.notifyLevel\.all\.title/ }));
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
    expect(document.activeElement).toBe(trigger());

    fireEvent.click(trigger());
    fireEvent.keyDown(screen.getByRole('menu'), { key: 'Tab' });
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
    expect(document.activeElement).toBe(trigger());
  });

  it('keeps the level and says so when the save fails', async () => {
    client.setNotificationLevel.mockRejectedValue(new Error('offline'));
    renderMenu();
    await waitFor(() => expect(trigger()).toHaveAccessibleName(/mentions/));
    fireEvent.click(trigger());

    fireEvent.click(screen.getByRole('menuitemradio', { name: /flow\.notifyLevel\.all\.title/ }));

    await waitFor(() => expect(toast.error).toHaveBeenCalledWith('flow.notifyLevel.failed'));
    await waitFor(() => expect(trigger()).toHaveAccessibleName(/mentions/));
  });
});

describe('level copy', () => {
  // The keys are built from the level, so the key-resolution guard cannot see them.
  it.each(['en', 'ar', 'fr'])('has every level in %s', (lang) => {
    const file = path.resolve(__dirname, `../../../locales/${lang}/flow.json`);
    const copy = JSON.parse(fs.readFileSync(file, 'utf8')).notifyLevel;
    for (const level of LEVELS) {
      expect(typeof copy[level].title).toBe('string');
      expect(typeof copy[level].description).toBe('string');
      expect(typeof copy.saved[level]).toBe('string');
    }
  });
});
