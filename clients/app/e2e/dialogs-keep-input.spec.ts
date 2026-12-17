import { encodeGetLeadResponse } from '@voxire/voxie/crm/sales/v1/types';
import { expect, test, type Locator, type Page } from './fixtures';
import { PORTAL_URL, stubPortalSession } from './portal-session';
import { stubStatuses } from './support/flow-statuses';
import { captureForPR } from './support/screenshot';

/**
 * End-to-end: leaving a form dialog must not lose what was typed. These run in
 * a browser because the order in which Escape, focus and pointer events reach
 * a dialog and the popup inside it only exists there.
 */

const API_URL = 'http://localhost:9999';

async function open(page: Page, appId: string, permissions: string[], path: string) {
  // The last route registered wins, so this only answers what nothing else does.
  await page.route(`${API_URL}/${appId}/**`, (route) => route.fulfill({ json: {} }));
  await stubPortalSession(page, page.context(), { isOwner: true, appIds: [appId], permissions });
  await page.route(`${API_URL}/hub/subscription/v1/my`, (route) =>
    route.fulfill({ json: { subscription: null } })
  );
  if (appId === 'erp') {
    await page.route(`${API_URL}/erp/category/v1/categories**`, (route) =>
      route.fulfill({ json: { categories: [{ id: '1', name: 'Beverages', description: '' }] } })
    );
    await page.route(`${API_URL}/erp/product/v1/products**`, (route) =>
      route.fulfill({
        json: {
          products: [{ id: '1', name: 'Single origin Arabica coffee beans, 1 kg bag', sku: 'A-1' }],
          total: 1,
          has_more: false,
        },
      })
    );
  }
  if (appId === 'hr') {
    await page.route(`${API_URL}/hr/config`, (route) =>
      route.fulfill({
        json: { config: { id: 1, setup_completed_at: '1767225600', currency: 'USD' } },
      })
    );
  }
  if (appId === 'flow') {
    await page.route(/localhost:9999\/flow\/project\/v2\/projects(\?.*)?$/, (route) =>
      route.fulfill({
        json: { projects: [{ id: '1', name: 'Menu refresh', color: '#64C5B9', taskCount: 0 }] },
      })
    );
    await stubStatuses(page);
  }
  await page.goto(`${PORTAL_URL}${path}`);
}

const question = (page: Page) => page.getByRole('dialog', { name: 'Discard what you typed?' });

/** Presses on the shade, in the corner that no dialog covers. */
const clickOutside = (page: Page) => page.mouse.click(4, 4);

async function expectQuestionThenKeep(page: Page, input: Locator, value: string) {
  await expect(question(page)).toBeVisible();
  await question(page).getByRole('button', { name: 'Keep editing' }).click();
  await expect(question(page)).toBeHidden();
  // The question's own shade fades out; a click on it would not reach the form.
  await expect(page.locator('.fixed.inset-0[data-state="closed"]')).toHaveCount(0);
  await expect(input).toHaveValue(value);
  await expect(input).toBeFocused();
}

test.describe('New Product', () => {
  const dialog = (page: Page) => page.getByTestId('quick-add-product-modal');
  const name = (page: Page) => page.getByTestId('qap-name');

  test.beforeEach(async ({ page }) => {
    await open(page, 'erp', ['erp:products:view', 'erp:products:create'], '/erp/products');
    await page.getByTestId('products-new-button').click();
    await expect(dialog(page)).toBeVisible();
  });

  test('types into the name field right after opening', async ({ page }) => {
    await page.keyboard.type('Arabica');
    await expect(name(page)).toHaveValue('Arabica');
    await expect(dialog(page)).toHaveCSS('background-color', 'rgba(0, 0, 0, 0.5)');
    await captureForPR(page, `new-product-${page.viewportSize()!.width}`);
  });

  test('closes at once while nothing was typed', async ({ page }) => {
    await page.keyboard.press('Escape');
    await expect(dialog(page)).toBeHidden();
    await page.getByTestId('products-new-button').click();
    await clickOutside(page);
    await expect(dialog(page)).toBeHidden();
  });

  test('asks on Escape, the X and a click outside', async ({ page }) => {
    await page.keyboard.type('Arabica');
    await page.keyboard.press('Escape');
    await captureForPR(page, `new-product-question-${page.viewportSize()!.width}`);
    await expectQuestionThenKeep(page, name(page), 'Arabica');
    await dialog(page).getByRole('button', { name: 'Close' }).click();
    await expectQuestionThenKeep(page, name(page), 'Arabica');
    await clickOutside(page);
    await expectQuestionThenKeep(page, name(page), 'Arabica');

    // Escape answers the question with "keep", and only that.
    await page.keyboard.press('Escape');
    await expect(question(page)).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(question(page)).toBeHidden();
    await expect(name(page)).toHaveValue('Arabica');

    await page.keyboard.press('Escape');
    await question(page).getByRole('button', { name: 'Discard' }).click();
    await expect(dialog(page)).toBeHidden();
    await expect(page.getByTestId('products-new-button')).toBeFocused();
    await page.getByTestId('products-new-button').click();
    await expect(name(page)).toHaveValue('');
  });

  test('stays open when a text selection ends outside', async ({ page }) => {
    await page.keyboard.type('Arabica');
    const box = (await name(page).boundingBox())!;
    await page.mouse.move(box.x + 60, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(4, box.y + box.height / 2, { steps: 5 });
    await page.mouse.up();
    await expect(question(page)).toBeHidden();
    await expect(name(page)).toHaveValue('Arabica');
  });

  test('Escape with the category list open closes only the list', async ({ page }) => {
    await page.keyboard.type('Arabica');
    const category = page.getByTestId('qap-category');
    await category.focus();
    await page.keyboard.press('Alt+ArrowDown');
    await expect.poll(() => category.evaluate((el) => el.matches(':open'))).toBe(true);
    await page.keyboard.press('Escape');
    await expect.poll(() => category.evaluate((el) => el.matches(':open'))).toBe(false);
    await expect(question(page)).toBeHidden();
    await expect(name(page)).toHaveValue('Arabica');
  });
});

test.describe('New Task', () => {
  const dialog = (page: Page) => page.getByRole('dialog', { name: 'New task' });
  const title = (page: Page) => page.getByPlaceholder('Task name');

  test.beforeEach(async ({ page }) => {
    await open(page, 'flow', ['flow:tasks:view', 'flow:projects:view'], '/flow/my-tasks');
    await expect(page.locator('main')).toBeVisible();
    await expect(async () => {
      await page.keyboard.press('c');
      await expect(title(page)).toBeVisible({ timeout: 1000 });
    }).toPass();
  });

  test('closes at once while nothing was typed', async ({ page }) => {
    await page.keyboard.press('Escape');
    await expect(title(page)).toBeHidden();
  });

  test('asks on Escape, the X and a click outside', async ({ page }) => {
    await title(page).fill('Ship the menu');
    await page.keyboard.press('Escape');
    await captureForPR(page, `new-task-question-${page.viewportSize()!.width}`);
    await expectQuestionThenKeep(page, title(page), 'Ship the menu');
    await dialog(page).getByRole('button', { name: 'Close' }).click();
    await expectQuestionThenKeep(page, title(page), 'Ship the menu');
    await clickOutside(page);
    await expectQuestionThenKeep(page, title(page), 'Ship the menu');
    await page.keyboard.press('Escape');
    await question(page).getByRole('button', { name: 'Discard' }).click();
    await expect(title(page)).toBeHidden();
  });

  test('Escape closes the project list or date picker before the dialog', async ({ page }) => {
    await title(page).fill('Ship the menu');
    const project = dialog(page).getByRole('button', { name: /personal/i });
    const option = page.getByRole('button', { name: 'Menu refresh' });
    await project.click();
    await expect(option).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(option).toBeHidden();
    await expect(question(page)).toBeHidden();

    await project.click();
    await expect(option).toBeVisible();
    await title(page).click();
    await expect(option).toBeHidden();

    await dialog(page).getByRole('button', { name: 'Due Date', exact: true }).click();
    await expect(page.getByRole('gridcell').first()).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('gridcell')).toHaveCount(0);
    await expect(question(page)).toBeHidden();
    await expect(title(page)).toHaveValue('Ship the menu');
  });
});

test('Escape closes only the date picker in another dialog that uses it', async ({ page }) => {
  await open(page, 'flow', ['flow:tasks:view', 'flow:projects:view'], '/flow/leave');
  await page.getByRole('button', { name: 'Request time off' }).first().click();
  const dialog = page.getByRole('dialog', { name: 'Request time off' });
  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: 'Start date' }).click();
  await expect(page.getByRole('gridcell').first()).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('gridcell')).toHaveCount(0);
  await expect(dialog).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
});

test('New Purchase Order keeps its item row inside the dialog', async ({ page }) => {
  await open(page, 'erp', ['erp:purchasing:view', 'erp:purchasing:create'], '/erp/purchasing');
  await page.getByRole('button', { name: 'New Order' }).first().click();
  const panel = page.getByRole('heading', { name: 'New Purchase Order' }).locator('..');
  await expect(panel).toBeVisible();
  await captureForPR(page, `purchase-order-${page.viewportSize()!.width}`);
  expect(await panel.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
});

test('Add Department shades the whole page', async ({ page }) => {
  await open(page, 'hr', ['hr:departments:view', 'hr:departments:manage'], '/hr/departments');
  await page.getByRole('button', { name: 'Add Department' }).first().click();
  const heading = page.getByRole('heading', { name: 'New Department' });
  await expect(heading).toBeVisible();
  await captureForPR(page, `add-department-${page.viewportSize()!.width}`);
  const shade = await heading.evaluate((el) => {
    let node: Element | null = el;
    while (node && getComputedStyle(node).position !== 'fixed') node = node.parentElement;
    const box = node?.getBoundingClientRect();
    return box && [box.x, box.y, box.width, box.height];
  });
  const { width, height } = page.viewportSize()!;
  expect(shade).toEqual([0, 0, width, height]);
});

test('leave screens say that no employee record is linked', async ({ page }) => {
  const asked: string[] = [];
  page.on('request', (request) => asked.push(request.url()));
  await open(page, 'hr', ['hr:leave:view', 'hr:leave:approve'], '/hr/leave/new');
  await page.route(`${API_URL}/hr/employees/me`, (route) =>
    route.fulfill({ status: 404, json: { message: 'No employee record is linked' } })
  );
  await page.route(/localhost:9999\/hr\/leave\/v1\/types(\?.*)?$/, (route) =>
    route.fulfill({ json: { leave_types: [{ id: '3', name: 'Annual Leave', color: '#22c55e' }] } })
  );
  await page.reload();
  await expect(page.getByRole('button', { name: 'Submit Request' })).toBeDisabled();
  await expect(page.getByRole('alert')).toContainText('not linked to an employee profile');
  for (const date of await page.locator('input[type="date"]').all()) {
    const box = (await date.boundingBox())!;
    expect(box.x + box.width).toBeLessThanOrEqual(page.viewportSize()!.width - 20);
  }
  await captureForPR(page, `leave-request-${page.viewportSize()!.width}`);
  await page.goto(`${PORTAL_URL}/hr/leave`);
  await expect(page.getByText('No employee profile linked')).toBeVisible();
  await captureForPR(page, `my-leave-${page.viewportSize()!.width}`);
  expect(asked.filter((url) => url.includes('/hr/leave/v1/balances'))).toEqual([]);
});

test('converting a lead without contact details says no customer is made', async ({ page }) => {
  await page.context().addCookies([{ name: 'language', value: 'ar', url: PORTAL_URL }]);
  await open(page, 'crm', ['crm:customers:view', 'crm:customers:edit'], '/');
  await page.route(`${API_URL}/crm/sales/v1/leads/11`, (route) =>
    route.fulfill({
      json: encodeGetLeadResponse({
        lead: { id: '11', firstName: 'Rana', status: 'new', billing: 'one_time', createdAt: '1' },
      }),
    })
  );
  await page.goto(`${PORTAL_URL}/crm/sales/leads/11`);
  await page.getByRole('button', { name: /تحويل/ }).first().click();
  await expect(page.getByText(/لن يصبح الشخص عميلًا/)).toBeVisible();
  await captureForPR(page, `convert-lead-ar-${page.viewportSize()!.width}`);
});
