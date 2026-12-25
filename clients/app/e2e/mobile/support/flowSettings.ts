import {
  encodeGetUserSettingsResponse,
  encodeUpdateUserSettingsResponse,
} from '@voxire/voxie/flow/setting/v1/types';
import {
  encodeGetStatusTemplateResponse,
  type StatusTemplateItem,
} from '@voxire/voxie/flow/status/v2/types';
import { encodeResolveMyFeaturesResponse } from '@voxire/voxie/hub/feature/v1/types';
import type { Locator } from '@playwright/test';
import { expect, type BrowserContext, type Page } from '../../fixtures';
import { FLOW_NOW, flowProject, stubFlowWorkspace } from './flow';
import { PORTAL_URL, type MobileLanguage } from './session';

export type FlowSettingsSection = 'statuses' | 'sidebar' | 'labels' | 'bin';

/** A write the page sent to the Work API, with the body as it went out. */
export interface FlowWrite {
  call: string;
  body: Record<string, unknown> | null;
}

export const STATUS_TEMPLATE: StatusTemplateItem[] = [
  { name: 'Backlog', bucket: 'backlog', legacyStatus: 'backlog', color: '#8b5cf6', sortOrder: 0 },
  {
    name: 'In Progress',
    bucket: 'active',
    legacyStatus: 'in_progress',
    color: '#3b82f6',
    sortOrder: 10,
  },
  { name: 'قيد المراجعة', bucket: 'active', color: '#f97316', sortOrder: 20 },
  { name: 'Done', bucket: 'done', legacyStatus: 'done', color: '#22c55e', sortOrder: 30 },
];

/** Two names that only differ past their first 20 letters, then an Arabic one. */
export const BIN_PROJECTS = [
  { id: '31', name: 'Website refresh for the Hamra branch' },
  { id: '32', name: 'Website refresh for the Verdun branch' },
  { id: '33', name: 'تجديد الموقع لفرع الأشرفية' },
].map((project) => flowProject({ ...project, purgeAt: '2026-04-15T00:00:00Z' }));

const SETTINGS = {
  taskAssigned: true,
  taskComments: false,
  mentions: true,
  statusChanges: true,
  weeklyDigest: false,
  emailNotifications: true,
};

/**
 * Opens one Work section of the Settings window. The user settings and the
 * status template keep what the page saves, so a reload shows it again.
 */
export async function openFlowSettings(
  page: Page,
  context: BrowserContext,
  section: FlowSettingsSection,
  {
    language = 'en',
    sidebarPreferences,
  }: { language?: MobileLanguage; sidebarPreferences?: string } = {}
): Promise<{ content: Locator; writes: FlowWrite[]; reopen: () => Promise<void> }> {
  await stubFlowWorkspace(page, context, {
    language,
    archivedProjects: BIN_PROJECTS,
    now: FLOW_NOW,
  });
  const writes: FlowWrite[] = [];
  page.on('request', (request) => {
    const url = new URL(request.url());
    if (['GET', 'OPTIONS'].includes(request.method()) || !url.pathname.startsWith('/flow/')) return;
    if (url.host !== 'localhost:9999') return;
    writes.push({ call: `${request.method()} ${url.pathname}`, body: request.postDataJSON() });
  });

  await page.route('**/hub/feature/v1/features/me', (route) =>
    route.fulfill({
      json: encodeResolveMyFeaturesResponse({
        features: { 'app.flow.labelCreate': { enabled: true } },
      }),
    })
  );
  let settings: Record<string, unknown> = encodeGetUserSettingsResponse({
    ...SETTINGS,
    sidebarPreferences,
  });
  await page.route('**/flow/setting/v1/settings', (route) => {
    if (route.request().method() === 'GET') return route.fulfill({ json: settings });
    settings = route.request().postDataJSON();
    return route.fulfill({ json: encodeUpdateUserSettingsResponse({}) });
  });
  let template: Record<string, unknown> = encodeGetStatusTemplateResponse({
    statuses: STATUS_TEMPLATE,
  });
  await page.route('**/flow/status/v2/status-template', (route) => {
    if (route.request().method() !== 'GET') template = route.request().postDataJSON();
    return route.fulfill({ json: template });
  });

  const content = page.locator('.settings-modal-content');
  const reopen = async (): Promise<void> => {
    await page.goto(`${PORTAL_URL}/settings/flow?section=${section}`);
    // The first visit waits for the dev server to compile the page.
    await expect(content.locator('.portal-flow-settings h2').first()).toBeVisible({
      timeout: 40_000,
    });
  };
  await reopen();
  return { content, writes, reopen };
}
