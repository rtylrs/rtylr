import React, { Suspense } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, render, screen } from '@testing-library/react';
import { MemoryRouter, Route, Routes } from 'react-router-dom';

const { flag } = vi.hoisted(() => ({ flag: { on: false } }));

vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: () => flag.on,
}));
vi.mock('./index', () => ({ default: () => <h1>Register screen</h1> }));
vi.mock('../cash-drop', () => ({ default: () => <h1>Cash screen</h1> }));

import { CashDropRoute, RegisterRoute } from './registerRoutes';

function renderAt(path: string) {
  return render(
    <MemoryRouter initialEntries={[path]}>
      <Suspense fallback={null}>
        <Routes>
          <Route path="/cash-drop" element={<CashDropRoute />} />
          <Route path="/register" element={<RegisterRoute />} />
        </Routes>
      </Suspense>
    </MemoryRouter>,
  );
}

describe('Register and Cash routes', () => {
  afterEach(cleanup);

  it.each(['/cash-drop', '/register'])('opens the Cash screen from %s while the flag is off', async (path) => {
    flag.on = false;
    renderAt(path);
    expect(await screen.findByRole('heading', { name: 'Cash screen' })).toBeTruthy();
  });

  it.each(['/cash-drop', '/register'])('opens the Register from %s while the flag is on', async (path) => {
    flag.on = true;
    renderAt(path);
    expect(await screen.findByRole('heading', { name: 'Register screen' })).toBeTruthy();
  });
});
