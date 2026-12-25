import type { Locator, Page } from '@playwright/test';
import { test, expect } from './fixtures';
import { FINANCE_URL, FIN_INVOICE_ID, stubFinanceWorkspace } from './mobile/support/finance';

/**
 * What the phone fixes must leave alone at 1280px: the Expenses, Invoices and
 * Bills tables keep their roles, columns and column order, and the invoice
 * detail keeps its two columns. Everything is measured in the browser, so a
 * change of markup or styles that keeps the layout still passes.
 */
test.use({ viewport: { width: 1280, height: 720 } });

// The viewport is fixed here, so the 390px project would only repeat the run.
test.beforeEach(() => {
  test.skip(test.info().project.name === 'chromium-390', 'the width is set in this file');
});

interface TableCase {
  path: string;
  headers: string[];
  /** Text that picks the row to read, and what its cells say in order. */
  row: string;
  cells: (string | RegExp)[];
}

const tables: TableCase[] = [
  {
    path: '/expenses',
    headers: ['Date', 'Description', 'Category', 'Supplier', 'Status', 'Amount'],
    row: 'Oat milk and pastries',
    cells: [
      'Mar 8',
      /^Oat milk and pastries/,
      'Ingredients and supplies',
      'Beirut Dairy Cooperative',
      'Approved',
      '$86.45',
    ],
  },
  {
    path: '/invoices',
    headers: ['', 'Invoice #', 'Client', 'Amount', 'Status', 'Due Date', 'Actions'],
    row: 'INV-2026-0431',
    cells: ['', 'INV-2026-0431', 'Cedar Roastery', '$1,840.40', 'Overdue', '2026-03-01', /View/],
  },
  {
    path: '/bills',
    headers: ['', 'Bill #', 'Vendor', 'Category', 'Amount', 'Due', 'Status', ''],
    row: '7319',
    cells: [
      '',
      '7319',
      'Beirut Dairy Cooperative',
      '',
      '$918.35',
      '2026-03-07',
      'overdue',
      'Schedule',
    ],
  },
];

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

async function boxOf(target: Locator): Promise<Box> {
  const box = await target.boundingBox();
  if (!box) throw new Error('The element is not drawn');
  return box;
}

const boxesOf = async (targets: Locator): Promise<Box[]> =>
  Promise.all((await targets.all()).map(boxOf));

async function open(page: Page, path: string): Promise<Locator> {
  await page.goto(`${FINANCE_URL}${path}`);
  await expect(page.getByRole('main').last().getByRole('table')).toBeVisible();
  return page.getByRole('main').last();
}

for (const { path, headers, row, cells } of tables) {
  test(`${path} keeps its table and column order at 1280`, async ({ page, context }) => {
    await stubFinanceWorkspace(page, context);
    const table = (await open(page, path)).getByRole('table');
    const headerCells = table.getByRole('columnheader');
    const rowCells = table.getByRole('row').filter({ hasText: row }).getByRole('cell');
    await expect(headerCells).toHaveText(headers);
    await expect(rowCells).toHaveText(cells);

    const headerBoxes = await boxesOf(headerCells);
    const cellBoxes = await boxesOf(rowCells);
    for (const [index, header] of headerBoxes.entries()) {
      const cell = cellBoxes[index];
      expect(Math.abs(cell.x - header.x), `${headers[index]} sits over its cells`).toBeLessThan(1);
      expect(Math.abs(cell.width - header.width)).toBeLessThan(1);
      expect(cell.y).toBeGreaterThanOrEqual(header.y + header.height - 1);
      if (index === 0) continue;
      const previous = headerBoxes[index - 1];
      expect(header.x).toBeGreaterThanOrEqual(previous.x + previous.width - 1);
      expect(Math.abs(header.y - previous.y)).toBeLessThan(1);
      expect(Math.abs(cell.y - cellBoxes[index - 1].y)).toBeLessThan(1);
    }
  });
}

/** The two boxes that part an invoice's lines from its summary, wherever they sit in the markup. */
async function invoiceColumns(lines: Locator, summary: Locator): Promise<[Box, Box]> {
  const other = await summary.elementHandle();
  return lines.evaluate((start, end): [Box, Box] => {
    if (!end) throw new Error('The summary is not drawn');
    let left: Element = start;
    while (left.parentElement && !left.parentElement.contains(end)) left = left.parentElement;
    let right: Element = end;
    while (right.parentElement && right.parentElement !== left.parentElement) {
      right = right.parentElement;
    }
    const box = (element: Element): Box => {
      const { x, y, width, height } = element.getBoundingClientRect();
      return { x, y, width, height };
    };
    return [box(left), box(right)];
  }, other);
}

test('invoice detail keeps two columns at 1280', async ({ page, context }) => {
  await stubFinanceWorkspace(page, context);
  const main = await open(page, `/invoices/${FIN_INVOICE_ID}`);
  const lines = main.getByRole('table');
  await expect(lines.getByRole('columnheader')).toHaveText([
    'Description',
    'Qty',
    'Price',
    'Total',
  ]);
  const cards = ['Summary', 'History', 'Client', 'Project'].map((name) =>
    main.getByText(name, { exact: true })
  );
  for (const card of cards) await expect(card).toBeVisible();

  const [invoice, side] = await invoiceColumns(lines, cards[0]);
  expect(side.x).toBeGreaterThanOrEqual(invoice.x + invoice.width);
  expect(Math.abs(side.y - invoice.y)).toBeLessThan(1);
  expect(invoice.width / side.width).toBeCloseTo(2, 1);
  expect(side.x + side.width).toBeLessThanOrEqual(1280);

  const cardBoxes = await Promise.all(cards.map(boxOf));
  for (const [index, card] of cardBoxes.entries()) {
    expect(card.x).toBeGreaterThanOrEqual(side.x);
    if (index > 0) expect(card.y).toBeGreaterThan(cardBoxes[index - 1].y);
  }
});
