import path from 'node:path';
import { GuideProvider } from '@voxire/guide';
import { initTestI18nFrom } from '../../../../../test/i18nTestInstance';
import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import ProjectViewTabs from './ProjectViewTabs';
import { initTestI18n } from '../../shared/testing/i18n';
import { DESKTOP_WIDTH, MOBILE_WIDTH, setViewportWidth } from '../../../../../test/viewport';
// The bell reads the caller's levels from the server; it has its own tests.
vi.mock('./components/ProjectNotifyMenu', () => ({
  default: () => <button type="button">Notifications</button>,
}));
const state = vi.hoisted(() => ({
  pathname: '/flow/p/2',
  canAdminister: true,
  canCreate: true,
  developer: false,
  bin: undefined as { archivedAt?: string; purgeAt?: string } | undefined,
  restore: vi.fn(),
}));
vi.mock('../projects-v2/useAllProjects', () => ({ useProject: () => ({ data: state.bin }) }));
vi.mock('../projects-v2/useBin', () => ({
  useRestoreProject: () => ({ mutate: state.restore, isPending: false }),
}));
vi.mock('../projects-v2/useDeveloperMode', () => ({
  useIsDeveloperProject: () => state.developer,
}));
vi.mock('../../shared/lib/currentUser', () => ({
  useCanCreateTask: () => state.canCreate,
  useCanAdministerProject: () => state.canAdminister,
}));
vi.mock('../../shared/stores/userStore', () => ({
  useUserStore: (selector: (value: unknown) => unknown) =>
    selector({
      user: {
        effectiveAccess: {
          isOwner: state.canCreate,
          subscribedApps: ['flow'],
          apps: [],
          dashPermissions: [],
          appPermissions: {},
        },
      },
    }),
}));
beforeEach(async () => {
  await initTestI18n();
  state.pathname = '/flow/p/2';
  state.canAdminister = true;
  state.canCreate = true;
  state.developer = false;
  state.bin = undefined;
  state.restore.mockClear();
});

const mockUseFeatureFlag = vi.fn();

vi.mock('@tanstack/react-router', () => ({
  useLocation: () => ({ pathname: state.pathname }),
  Link: ({
    children,
    to,
    className,
    style,
    ...props
  }: React.PropsWithChildren<{
    to: string;
    className?: string;
    style?: React.CSSProperties;
  }>) => (
    <a href={to} className={className} style={style} {...props}>
      {children}
    </a>
  ),
}));

vi.mock('@voxire/config', () => ({
  useFeatureFlag: (flag: string) => mockUseFeatureFlag(flag),
  FLAG_KEYS: {
    APP_FLOW_PREVIEW_ROUTES: 'app.flow.previewRoutes',
    APP_FLOW_RELEASES: 'app.flow.releases',
  },
}));

function renderTabs(
  project: { name: string; color: string; icon?: string; taskCount?: number } = {
    name: 'Test Project',
    color: '#64C5B9',
  }
) {
  return render(
    <ProjectViewTabs project={project} projectId="2" taskCount={3} onNewTask={vi.fn()} />
  );
}

it.each([0, 329])('uses the project total of %i even when the view has three rows', (taskCount) => {
  renderTabs({ name: 'Test Project', color: '#64C5B9', taskCount });
  expect(screen.getByTitle(`${taskCount} tasks`)).toHaveTextContent(String(taskCount));
});

describe('ProjectViewTabs preview-route gating', () => {
  it('shows Releases on developer projects only, with app.flow.releases on (T-378)', () => {
    mockUseFeatureFlag.mockImplementation((flag: string) => flag === 'app.flow.releases');
    const { unmount } = renderTabs();
    expect(screen.queryByText('Releases')).not.toBeInTheDocument();
    unmount();
    state.developer = true;
    renderTabs();
    expect(screen.getByText('Releases').closest('a')).toHaveAttribute(
      'href',
      '/flow/p/$projectId/releases'
    );
  });

  it('hides Overview, but not Timeline, when the preview-routes flag is off', () => {
    mockUseFeatureFlag.mockReturnValue(false);
    renderTabs();

    expect(screen.queryByText('Overview')).not.toBeInTheDocument();
    // Timeline shipped with T-342.
    expect(screen.getByText('Timeline')).toBeInTheDocument();

    // The Dashboard view shows server figures since T-567, so it is no longer
    // a preview.
    expect(screen.getByText('Dashboard')).toBeInTheDocument();
    expect(screen.getByText('Board')).toBeInTheDocument();
    expect(screen.getByText('List')).toBeInTheDocument();
    expect(screen.getByText('Calendar')).toBeInTheDocument();
  });

  it('shows all tabs when the preview-routes flag is on', () => {
    mockUseFeatureFlag.mockReturnValue(true);
    renderTabs();

    expect(screen.getByText('Overview')).toBeInTheDocument();
    expect(screen.getByText('Timeline')).toBeInTheDocument();
    expect(screen.getByText('Dashboard')).toBeInTheDocument();
    expect(screen.getByText('Board')).toBeInTheDocument();
    expect(screen.getByText('List')).toBeInTheDocument();
    expect(screen.getByText('Calendar')).toBeInTheDocument();
  });
});

describe('ProjectViewTabs shows the project glyph (#1085)', () => {
  it('draws an svg tinted with the project colour, not a bare dot', () => {
    // The header carried a plain coloured dot, which said nothing the sidebar
    // dot was not already saying. G-C5 wants the colour on the header icon.
    const { container } = renderTabs({ name: 'Web', color: '#112233', icon: 'rocket' });

    const tinted = [...container.querySelectorAll('svg')].filter((el) =>
      (el.getAttribute('style') ?? '').includes('112233')
    );
    expect(tinted, 'no svg carries the project colour').toHaveLength(1);
  });

  it('falls back to a glyph when the project has no icon', () => {
    // A project created before icons existed has none, and the header must
    // still render something rather than an empty box.
    const { container } = renderTabs({ name: 'Web', color: '#112233' });
    expect(container.querySelector('svg')).toBeInTheDocument();
  });

  it('renders the icon at the header size, not the row size', () => {
    // G-I1: 16px in rows, 20px in headers.
    const { container } = renderTabs({ name: 'Web', color: '#112233', icon: 'rocket' });
    const tinted = [...container.querySelectorAll('svg')].find((el) =>
      (el.getAttribute('style') ?? '').includes('112233')
    );
    expect(tinted?.getAttribute('width')).toBe('20');
  });
});

describe('Portal project navigation', () => {
  it.each([
    ['/flow/p/2', 'Board'],
    ['/flow/p/2/calendar', 'Calendar'],
  ])('marks the current view at %s', (pathname, label) => {
    state.pathname = pathname;
    renderTabs();
    expect(screen.getByRole('link', { name: label })).toHaveAttribute('aria-current', 'page');
  });
  it('hides creation and settings for a viewer', () => {
    state.canCreate = false;
    state.canAdminister = false;
    renderTabs();
    expect(screen.queryByRole('button', { name: 'New task' })).not.toBeInTheDocument();
    expect(screen.queryByRole('link', { name: 'Settings' })).not.toBeInTheDocument();
  });
});

describe('focus order', () => {
  const VIEWS = ['Backlog', 'Board', 'List', 'Timeline', 'Calendar', 'Dashboard'];
  const names = () =>
    [...document.querySelectorAll('a, button')].map(
      (control) => control.getAttribute('aria-label') ?? control.textContent?.trim()
    );
  const show = (width: number) => {
    setViewportWidth(width);
    render(
      <ProjectViewTabs
        project={{ name: 'Test Project', color: '#64C5B9' }}
        projectId="2"
        taskCount={3}
        onNewTask={vi.fn()}
        rightSlot={<button type="button">Group</button>}
      />
    );
  };
  beforeEach(() => mockUseFeatureFlag.mockReturnValue(false));
  afterEach(() => setViewportWidth(DESKTOP_WIDTH));

  it('follows the rows a phone shows', () => {
    show(MOBILE_WIDTH);
    expect(names().slice(0, 9)).toEqual(['Notifications', 'Settings', ...VIEWS, 'Group']);
  });

  it('stays left to right on a desktop', () => {
    show(DESKTOP_WIDTH);
    expect(names()).toEqual(['Group', ...VIEWS, 'Notifications', 'Settings', 'New task']);
  });
});

describe('a project in the recycle bin', () => {
  beforeEach(() => {
    mockUseFeatureFlag.mockReturnValue(false);
    state.bin = { archivedAt: '2026-12-17T09:00:00Z', purgeAt: '2027-01-16T09:00:00Z' };
  });

  it.each([
    ['en', 'This project is in the recycle bin.', 'January 16, 2027', 'Restore project'],
    ['ar', 'هذا المشروع في سلة المحذوفات.', '16 يناير 2027', 'استعادة المشروع'],
    ['fr', 'Ce projet est dans la corbeille.', '16 janvier 2027', 'Restaurer le projet'],
  ])('says so, until when, and offers Restore (%s)', async (lang, notice, date, restore) => {
    await initTestI18n(lang);
    renderTabs();

    expect(screen.getByRole('status')).toHaveTextContent(notice);
    expect(screen.getByRole('status')).toHaveTextContent(date);
    fireEvent.click(screen.getByRole('button', { name: restore }));
    expect(state.restore).toHaveBeenCalledWith('2');
  });

  it.each([true, false])(
    'limits restore help to people who can restore (admin %s)',
    async (canRestore) => {
      await initTestI18nFrom(path.resolve(import.meta.dirname, '../../locales'), 'en', [
        path.resolve(import.meta.dirname, '../../../../locales'),
      ]);
      state.canAdminister = canRestore;
      const tabs = (showUnreleased: boolean) => (
        <GuideProvider
          value={{
            enabled: true,
            showUnreleased,
            language: 'en',
            dismissed: new Set(),
            revealAll: false,
            dismiss: vi.fn(),
            restore: vi.fn(),
          }}
        >
          <ProjectViewTabs
            project={{ name: 'Sample', color: 'currentColor' }}
            projectId="2"
            taskCount={3}
            onNewTask={vi.fn()}
            guide="flow.board"
          />
        </GuideProvider>
      );
      const view = render(tabs(false));
      expect(screen.queryByRole('button', { name: /^Help: / })).toBeNull();
      view.rerender(tabs(true));
      await screen.findByRole('button', { name: 'Help: Projects in the recycle bin' });
      expect(screen.getByRole('heading', { level: 1 })).toHaveAccessibleName('Sample');
      expect(screen.getByRole('button', { name: 'Help: Project board' }).closest('h1')).toBeNull();
      expect(!!screen.queryByRole('button', { name: 'Help: Restore a project' })).toBe(canRestore);
      expect(state.restore).not.toHaveBeenCalled();
    }
  );

  it('tells someone who may not restore it who can', () => {
    state.canAdminister = false;
    renderTabs();

    expect(screen.getByRole('status')).toHaveTextContent('A project admin can restore it.');
    expect(screen.queryByRole('button', { name: 'Restore project' })).not.toBeInTheDocument();
  });

  it('gives no date when there is none', () => {
    state.bin = { archivedAt: '2026-12-17T09:00:00Z' };
    renderTabs();

    expect(screen.getByRole('status')).not.toHaveTextContent('permanently deleted');
  });

  // Settings reads the list of live projects, so the link would open "Project
  // not found".
  it('has no link to its settings', () => {
    renderTabs();
    expect(screen.queryByRole('link', { name: 'Settings' })).not.toBeInTheDocument();
  });

  it('shows nothing of this on a live project', () => {
    state.bin = {};
    renderTabs();
    expect(screen.queryByRole('status')).not.toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Settings' })).toBeInTheDocument();
  });
});
