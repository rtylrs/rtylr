import { createServer } from 'vite';
import react from '@vitejs/plugin-react';
import http from 'node:http';
import { chromium, expect } from '@playwright/test';
import { mkdirSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
const query = () =>
  execFileSync(
    'docker',
    [
      'exec',
      'fixture-db',
      'mysql',
      '-uroot',
      '-pfixture',
      '-N',
      'verify',
      '-e',
      "SELECT content FROM conversation_messages WHERE role='assistant' ORDER BY id",
    ],
    { encoding: 'utf8' }
  ).trim();
const till = 'How much did we pay Example Supplies from the till in session 42?';
const stop = 'Show me a longer example for session 42.';
const interrupt = 'Interrupt the reply for session 42.';
let release,
  cancelled = false,
  tools = [],
  prompts = [];
const fake = http.createServer(async (req, res) => {
  let body = '';
  for await (const chunk of req) body += chunk;
  const data = JSON.parse(body),
    prompt = data.messages.at(-1).content;
  prompts.push(prompt);
  tools = data.tools.map((t) => t.function.name);
  console.log('Fixture received', prompt, tools);
  if (prompt === 'Simulate an unavailable provider.')
    return res.writeHead(503).end('PRIVATE_FIXTURE_DIAGNOSTIC');
  res.writeHead(200, { 'Content-Type': 'text/event-stream' });
  const emit = (content) =>
    res.write(`data: ${JSON.stringify({ choices: [{ delta: { content } }] })}\n\n`);
  const question = data.messages.findLast((m) => m.role === 'user').content;
  if (data.messages.at(-1).role === 'tool' && question === stop) {
    expect(prompt).toContain('12.25');
    res.on('close', () => {
      cancelled = true;
    });
    emit('Partial reply before cancellation.');
    return;
  }
  if (data.messages.at(-1).role === 'tool' && question === interrupt) {
    expect(prompt).toContain('12.25');
    emit('First paragraph before interruption.');
    setTimeout(() => res.destroy(), 600);
    return;
  }
  if ([till, stop, interrupt].includes(prompt)) {
    const call = {
      index: 0,
      id: 'lookup',
      type: 'function',
      function: { name: 'pos__list_cash_movements', arguments: '{"session_id":"42"}' },
    };
    return res.end(
      `data: ${JSON.stringify({ choices: [{ delta: { tool_calls: [call] }, finish_reason: 'tool_calls' }] })}\n\ndata: [DONE]\n\n`
    );
  }
  const group = JSON.parse(prompt).visible_nonvoid_groups[0];
  expect(group).toMatchObject({
    currency: 'USD',
    amount: '12.25',
    supplier_name: 'Example Supplies',
    from: 'drawer',
  });
  emit(`Session 42 shows ${group.currency} ${group.amount}`);
  release = () => {
    emit(` paid to ${group.supplier_name} from the drawer, pending review.`);
    res.end('data: [DONE]\n\n');
  };
});
fake.listen(9951, '127.0.0.1');
const vite = await createServer({
  configFile: false,
  plugins: [react()],
  optimizeDeps: { entries: ['caret-review.html'] },
  resolve: { dedupe: ['react', 'react-dom', '@tanstack/react-query'] },
  server: {
    host: '127.0.0.1',
    port: 9952,
    strictPort: true,
    proxy: { '/ai/': 'http://127.0.0.1:9950' },
    fs: { allow: ['..', '../..'] },
  },
});
await vite.listen();
const browser = await chromium.launch();
mkdirSync('review', { recursive: true });
const page = await browser.newPage({
  viewport: { width: 1080, height: 750 },
  reducedMotion: 'reduce',
});
page.on('pageerror', (e) => console.error(e.message));
page.on('console', (m) => {
  if (m.type() === 'error') console.error(m.text().slice(0, 240));
});
const base = 'http://127.0.0.1:9952';
await page.route('**/*', (r) => {
  const u = new URL(r.request().url());
  if (u.origin !== base) return r.abort();
  if (u.pathname.startsWith('/ai/')) return r.continue();
  if (['xhr', 'fetch'].includes(r.request().resourceType()))
    return r.fulfill({ json: { chats: [], messages: [], projects: [] } });
  return r.continue();
});
const box = page.getByLabel('Message Caret', { exact: true }),
  halt = page.getByRole('button', { name: 'Stop generating' });
const shot = (name) => page.screenshot({ path: `review/${name}.png`, animations: 'disabled' });
async function ask(q) {
  await page.goto(base + '/caret-review.html');
  await box.fill(q, { timeout: 20000 });
  if (q === till) await shot('compose');
  const posted = page.waitForResponse((r) => r.url() === base + '/ai/generate-text-stream');
  await box.press('Enter');
  const r = await posted;
  if (!r.ok()) throw Error(await r.text());
  expect(r.headers()['content-type']).toContain('text/event-stream');
}
try {
  await ask(till);
  await expect(page.getByText(/Session 42 shows USD 12.25/).first()).toBeVisible();
  await expect(halt).toBeVisible();
  await shot('streaming');
  expect(prompts[0]).toContain(till);
  expect(tools).toContain('pos__get_day_summary');
  expect(tools).toContain('pos__list_cash_movements');
  release();
  await expect(page.getByText(/pending review/).first()).toBeVisible();
  await expect(halt).toBeHidden();
  expect(query()).toBe('');
  await shot('complete');
  await ask(stop);
  await expect(page.getByText(/Partial reply before cancellation/).first()).toBeVisible();
  const stopped = page.waitForResponse((r) => r.url().endsWith('/ai/generate-text-stream/stop'));
  await halt.click();
  expect(await (await stopped).json()).toMatchObject({ stopped: true });
  await expect.poll(() => cancelled).toBe(true);
  expect(query()).toBe('');
  await expect(halt).toBeHidden();
  await shot('stopped');
  for (const [q, name] of [
    ['Simulate an unavailable provider.', 'error'],
    [interrupt, 'interrupted'],
  ]) {
    await ask(q);
    await expect(page.getByText(/couldn.t finish this answer/i).first()).toBeVisible({
      timeout: 12000,
    });
    await expect(halt).toBeHidden();
    expect(await page.locator('body').innerText()).not.toContain('PRIVATE_FIXTURE_DIAGNOSTIC');
    if (name === 'interrupted')
      await expect(page.getByText(/First paragraph before interruption/).first()).toBeVisible();
    await shot(name);
    expect(query()).not.toMatch(/First paragraph|Partial reply|12\.25|Example Supplies/);
  }
  console.log('Verified lookup, streamed result, no stored financial reply, Stop and errors.');
} catch (e) {
  console.error(e, (await page.locator('body').innerText()).slice(0, 800));
  await shot('diagnostic');
  process.exitCode = 1;
} finally {
  await browser.close();
  await vite.close();
  fake.closeAllConnections();
  fake.close();
}
