import { test, expect, type Page } from './fixtures';
import { stubPortalSession } from './portal-session';

function operatorSession() {
  return {
    operatorToken: 'synthetic-till-operator',
    operatorTokenExpiresAt: new Date(Date.now() + 60 * 60 * 1000).toISOString(),
  };
}

async function restoreTillSession(page: Page): Promise<void> {
  await page.addInitScript((operator) => {
    localStorage.setItem(
      'pos-terminal-context:1',
      JSON.stringify({ state: { businessId: '1', locationId: 10, terminalId: 20 }, version: 0 })
    );
    localStorage.setItem(
      'employee-session:1',
      JSON.stringify({
        state: {
          isActive: true,
          employee: {
            id: '1',
            posUserId: '11',
            locationId: 10,
            name: 'Sam Cashier',
            role: 'cashier',
            capabilities: {},
            ...operator,
          },
        },
        version: 0,
      })
    );
  }, operatorSession());
}

for (const isOwner of [true, false]) {
  test(`Standalone POS ${isOwner ? 'owner' : 'member'} requires terminal and PIN, then preserves the cart on navigation`, async ({
    page,
    context,
  }) => {
    await stubPortalSession(page, context, {
      isOwner,
      appIds: ['pos'],
      permissions: ['pos:orders:create', 'pos:orders:view'],
    });
    await page.route('http://localhost:9999/pos/settings/v1/settings', (r) =>
      r.fulfill({
        json: {
          settings: {
            business_profile: 'retail',
            features: { tables: false, kitchen_display: false, gift_cards: false },
          },
        },
      })
    );
    await page.route('http://localhost:9999/common/oauth/v1/me', (r) =>
      r.fulfill({ json: { user_id: '1', business_id: '1' } })
    );
    await page.route('http://localhost:9999/pos/access/v1/my-locations', (r) =>
      r.fulfill({
        json: { locations: [{ location_id: '10', name: 'Main location', is_active: true }] },
      })
    );
    await page.route('http://localhost:9999/pos/location/v1/locations', (r) =>
      r.fulfill({ json: { locations: [{ id: '10', name: 'Main location', is_active: true }] } })
    );
    await page.route('http://localhost:9999/pos/terminal/v1/terminals', (r) =>
      r.fulfill({
        json: {
          terminals: [
            { id: '20', branch_id: '10', name: 'Register A', type: 'web', is_active: true },
          ],
        },
      })
    );
    await page.route('http://localhost:9999/pos/access/v1/location-roster**', (r) =>
      r.fulfill({
        json: {
          roster: [
            {
              user_id: '1',
              name: 'Sam Cashier',
              has_pin: true,
              is_manager: false,
              pos_role: 'cashier',
            },
          ],
        },
      })
    );
    let authorized = false;
    let drawerLookups = 0;
    await page.route('http://localhost:9999/pos/session/v1/sessions/current**', (route) => {
      expect(route.request().method()).toBe('GET');
      if (authorized) drawerLookups++;
      return route.fulfill({
        json: { has_open_session: true, session: { id: '42', location_id: '10' } },
      });
    });
    await page.route('http://localhost:9999/pos/user/v1/users/verify-pin', (r) => {
      const request = r.request().postDataJSON();
      expect(request).toMatchObject({ location_id: '10', user_id: '1' });
      if (request.pin !== '2468')
        return r.fulfill({ status: 401, json: { message: 'Incorrect PIN' } });
      authorized = true;
      const operator = operatorSession();
      return r.fulfill({
        json: {
          user_id: '1',
          pos_user_id: '11',
          operator_token: operator.operatorToken,
          operator_token_expires_at: operator.operatorTokenExpiresAt,
          display_name: 'Sam Cashier',
          location_id: '10',
          role: 'cashier',
        },
      });
    });
    await page.route('http://localhost:9999/pos/menu-item/v1/catalog', (r) =>
      r.fulfill({
        json: {
          items: [
            {
              id: '30',
              name: 'Migration Coffee',
              sale_price: 5,
              category: 'Drinks',
              is_active: true,
            },
          ],
        },
      })
    );
    await page.route('http://localhost:9999/pos/terminal/v1/terminals/heartbeat', (r) =>
      r.fulfill({ json: {} })
    );
    await page.route('http://localhost:9999/pos/stock/v1/low-stock**', (r) =>
      r.fulfill({ json: { items: [] } })
    );
    await page.goto('http://localhost:5178');
    await page.getByRole('button', { name: /Register A/ }).click();
    await page.getByRole('button', { name: /Sam Cashier/ }).click();
    expect(authorized).toBe(false);
    await page.keyboard.type('2468');
    await page.getByRole('button', { name: 'Sign in', exact: true }).click();
    await expect(page.getByRole('button', { name: /Migration Coffee/ })).toBeVisible();
    expect(authorized).toBe(true);
    expect(drawerLookups).toBeGreaterThan(0);
    await page.getByRole('button', { name: /Migration Coffee/ }).click();
    await expect(page.getByRole('button', { name: /Charge/ })).toBeEnabled();
    await page.keyboard.press('Control+k');
    await page.keyboard.press('Escape');
    const beforeReload = drawerLookups;
    await page.reload();
    await expect(page.getByRole('button', { name: /Charge/ })).toBeEnabled();
    expect(drawerLookups).toBeGreaterThan(beforeReload);
    await expect(page.locator('.portal-shell')).toHaveCount(0);
    await expect(page.getByRole('link', { name: 'Tables', exact: true })).toHaveCount(0);
    await page.goto('http://localhost:5178/settings');
    await expect(page.getByRole('button', { name: 'Save Business Settings' })).toBeVisible();
  });
}

test('a remote receipt retains the order, delivery and item notes when detail fails', async ({
  page,
  context,
}) => {
  await stubPortalSession(page, context, { isOwner: true, appIds: ['pos'] });
  await restoreTillSession(page);
  await page.route('http://localhost:9999/common/oauth/v1/me', (r) =>
    r.fulfill({ json: { user_id: '1' } })
  );
  await page.route('http://localhost:9999/pos/settings/v1/settings', (r) =>
    r.fulfill({ json: { settings: { business_profile: 'restaurant' } } })
  );
  await page.route('http://localhost:9999/pos/receipt/v1/receipts**', (r) =>
    r.fulfill({
      json: {
        receipts: [
          {
            id: '46',
            order_number: 'ORD-46',
            total: 10,
            payment_status: 'paid',
            payment_method: 'cash',
            paid_at: '2026-12-17T08:00:00Z',
            note: 'Ring twice',
            delivery_address: '12 Hamra Street',
            items: [{ name: 'Burger', qty: 1, price: 10, note: 'No onion' }],
          },
        ],
      },
    })
  );
  await page.route('http://localhost:9999/pos/orders/v1/orders/46', (r) =>
    r.fulfill({ status: 404, json: { message: 'Order unavailable' } })
  );
  await page.goto('http://localhost:5178/receipts');
  const detail = page.waitForResponse('http://localhost:9999/pos/orders/v1/orders/46');
  await page
    .getByText(/ORD-46/)
    .first()
    .click();
  await detail;
  for (const text of ['Ring twice', '12 Hamra Street', 'No onion']) {
    await expect(page.locator('#receipt-target').getByText(text)).toBeVisible();
  }
  for (const width of [1280, 1024, 390]) {
    await page.setViewportSize({ width, height: 900 });
    await page.locator('#receipt-target').scrollIntoViewIfNeeded();
    await page.waitForTimeout(400);
    await page.screenshot({ path: `receipt-shots/receipt-${width}.png` });
    expect
      .soft(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
      .toBe(true);
  }
});

test('direct POS settings load the saved configuration before saving', async ({
  page,
  context,
}) => {
  await stubPortalSession(page, context, { isOwner: true, appIds: ['pos'] });
  await page.route('http://localhost:9999/common/oauth/v1/me', (r) =>
    r.fulfill({ json: { user_id: '1' } })
  );
  await restoreTillSession(page);
  await page.route('http://localhost:9999/pos/settings/v1/settings', (route) => {
    if (route.request().method() === 'PUT') {
      expect(route.request().postDataJSON()).toMatchObject({
        business_profile: 'restaurant',
        receipt_footer: 'Updated receipt',
        features: { tables: true },
      });
    }
    return route.fulfill({
      json: {
        settings: {
          business_profile: 'restaurant',
          receipt_footer: route.request().method() === 'PUT' ? 'Updated receipt' : 'Saved receipt',
          features: { tables: true },
        },
      },
    });
  });
  await page.goto('http://localhost:5178/settings');
  await expect(page.locator('textarea:not([aria-label="Message Caret"])')).toHaveValue(
    'Saved receipt'
  );
  await page.locator('textarea:not([aria-label="Message Caret"])').fill('Updated receipt');
  const save = page.waitForRequest(
    (r) => r.method() === 'PUT' && r.url().endsWith('/pos/settings/v1/settings')
  );
  await page.getByRole('button', { name: 'Save Business Settings' }).click();
  await save;
  await expect(page.getByText('POS settings saved', { exact: true })).toBeVisible();
});

test('POS settings failures show an error and retry without exposing defaults', async ({
  page,
  context,
}) => {
  await stubPortalSession(page, context, { isOwner: true, appIds: ['pos'] });
  await page.route('http://localhost:9999/common/oauth/v1/me', (r) =>
    r.fulfill({ json: { user_id: '1' } })
  );
  await restoreTillSession(page);
  let fail = true;
  await page.route('http://localhost:9999/pos/settings/v1/settings', (r) =>
    fail
      ? r.fulfill({ status: 503, json: { message: 'Settings unavailable' } })
      : r.fulfill({
          json: { settings: { business_profile: 'retail', receipt_footer: 'Recovered receipt' } },
        })
  );
  await page.goto('http://localhost:5178/settings');
  await expect(page.getByText('Something went wrong', { exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Save Business Settings' })).toHaveCount(0);
  fail = false;
  await page.getByRole('button', { name: 'Try again', exact: true }).click();
  await expect(page.locator('textarea:not([aria-label="Message Caret"])')).toHaveValue(
    'Recovered receipt'
  );
});
