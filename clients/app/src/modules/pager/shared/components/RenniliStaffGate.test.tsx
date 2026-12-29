import path from 'node:path';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { GuideMarker } from '@voxire/guide';
import { beforeAll, it, expect, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../test/i18nTestInstance';
import type { StandaloneSurface } from '../../../../shared/utils/BusinessRoute';
import RenniliStaffGate from './RenniliStaffGate';
const board = vi.hoisted(() => ({ marked: false }));
vi.mock('../../../../shared/utils/BusinessRoute', () => ({
  BusinessRoute: ({ standalone }: { standalone: StandaloneSurface }) =>
    standalone.shell(board.marked ? <GuideMarker topic="hub.account.email" /> : null),
}));
vi.mock('../lib/usePagerVenue', () => ({ usePagerVenue: () => ({}) }));
vi.mock('@tanstack/react-router', () => ({ Link: 'a', useRouterState: () => '/board' }));
vi.mock('../../../../shell/guidePreferences', () => ({
  useGuidePreferences: () => ({ enabled: true, dismissed: [] }),
  useSaveGuidePreferences: () => ({ mutate: vi.fn() }),
}));
beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../../../../locales')));
it('provides the staff board with Help and topic text', async () => {
  const view = render(<RenniliStaffGate />);
  expect(screen.queryByRole('button', { name: 'Show help markers' })).toBeNull();
  board.marked = true;
  view.rerender(<RenniliStaffGate />);
  await userEvent.click(await screen.findByRole('button', { name: 'Help: Email' }));
  expect(screen.getByRole('dialog', { name: 'Email' })).toBeInTheDocument();
  expect(
    screen.getByRole('button', { name: 'Show help markers', hidden: true })
  ).toBeInTheDocument();
});
