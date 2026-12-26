import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { createInstance } from 'i18next';
import { errAsync, okAsync, ResultAsync } from 'neverthrow';
import { I18nextProvider } from 'react-i18next';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import hrCommon from '../../locales/en/hrCommon.json';
import hrShifts from '../../locales/en/hrShifts.json';
import hrStaff from '../../locales/en/hrStaff.json';
import hrTimesheets from '../../locales/en/hrTimesheets.json';
import Schedule from './Schedule';
import Shifts from './Shifts';

const prefs = vi.hoisted(() => ({ sunday: false }));
vi.mock('../../shared/hooks/useHrExtras', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../shared/hooks/useHrExtras')>()),
  useHrSettings: () => ({
    data: {
      workWeekStart: prefs.sunday ? 'Sunday' : 'Monday',
      defaultWorkScheduleId: prefs.sunday ? '42' : undefined,
    },
  }),
}));
const transport = vi.hoisted(() => ({ get: vi.fn(), post: vi.fn() }));
vi.mock('../../shared/lib/clients', () => ({ hrTransport: transport }));

async function renderSchedule(page = <Schedule />) {
  const i18n = createInstance();
  await i18n.init({
    lng: 'en',
    resources: { en: { hrCommon: { hrCommon, hrShifts, hrStaff, hrTimesheets } } },
  });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <I18nextProvider i18n={i18n}>
      <QueryClientProvider client={client}>{page}</QueryClientProvider>
    </I18nextProvider>
  );
}

describe('weekly shift schedule', () => {
  let staffDirectoryDenied: boolean;
  beforeEach(() => {
    prefs.sunday = false;
    staffDirectoryDenied = false;
    vi.setSystemTime(new Date(2026, 11, 4, 12));
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL) => {
        const path = String(input);
        if (path.includes('/work-schedules'))
          return Response.json({
            schedules: [
              { id: '1', start_time: '01:00', end_time: '02:00' },
              { id: '42', start_time: '07:30', end_time: '16:30' },
            ],
            total: 2,
          });
        if (path.includes('/staff/')) {
          if (staffDirectoryDenied) return new Response(null, { status: 403 });
          return Response.json({
            staff: [
              {
                id: '31',
                first_name: 'Alex',
                last_name: 'Reed',
                email: 'alex@example.test',
                role: 'Barista',
              },
            ],
          });
        }
        if (path.includes('/department/')) return Response.json({ departments: [] });
        throw new Error('Unexpected request in schedule test');
      })
    );
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.resetAllMocks();
  });

  it('uses the saved Sunday week, default work hours and custom colour', async () => {
    prefs.sunday = true;
    transport.get.mockReturnValue(okAsync({ shifts: [], total: 0, limit: 50, offset: 0 }));
    transport.post.mockReturnValue(okAsync({ success: true }));
    await renderSchedule();
    const add = (await screen.findAllByRole('button', { name: hrShifts.schedule.addShift }))[0];
    await waitFor(() => expect(add).toBeEnabled());
    fireEvent.click(add);
    fireEvent.change(screen.getByRole('combobox'), { target: { value: '31' } });
    fireEvent.change(screen.getByLabelText(hrShifts.schedule.color), {
      target: { value: '#126789' },
    });
    fireEvent.click(screen.getByRole('button', { name: hrShifts.schedule.saveShift }));
    await waitFor(() =>
      expect(transport.post).toHaveBeenCalledWith(
        '/hr/shifts',
        expect.objectContaining({
          date: '2026-11-29',
          start_time: '07:30',
          end_time: '16:30',
          color: '#126789',
        })
      )
    );
  });

  it('shows a saved Friday shift after invalidation and a fresh load, including later pages', async () => {
    const rows = [
      { id: '21', staffId: '31', date: '2026-12-04', startTime: '07:00', endTime: '08:00' },
    ];
    transport.get.mockImplementation(
      (path: string, { params }: { params: { date: string; kind: string; offset?: number } }) => {
        expect(path).toBe('/hr/shifts');
        expect(params.kind).toBe('attendance');
        const day = rows.filter((row) => row.date === params.date);
        const offset = params.offset ?? 0;
        return okAsync({
          shifts: day.slice(offset, offset + 1),
          total: day.length,
          limit: 1,
          offset,
        });
      }
    );
    transport.post.mockImplementation(
      (
        path: string,
        body: { staff_id: number; date: string; start_time: string; end_time: string }
      ) => {
        expect(path).toBe('/hr/shifts');
        const row = {
          id: '22',
          staffId: String(body.staff_id),
          date: body.date,
          startTime: body.start_time,
          endTime: body.end_time,
        };
        rows.push(row);
        return okAsync({ shift: row });
      }
    );

    const view = await renderSchedule();
    fireEvent.click((await screen.findAllByRole('button', { name: '+ add shift' }))[4]);
    await screen.findByRole('option', { name: 'Alex Reed' });
    fireEvent.change(screen.getByRole('combobox'), { target: { value: '31' } });
    fireEvent.click(screen.getByRole('button', { name: hrShifts.schedule.saveShift }));

    async function expectFridayShifts() {
      const shift = await screen.findByRole('button', { name: /Alex Reed.*09:00.*17:00.*Barista/ });
      expect(screen.getByText('Fri').parentElement?.parentElement).toContainElement(shift);
      expect(screen.getAllByRole('button', { name: /Alex Reed.*Barista/ })).toHaveLength(2);
    }
    await expectFridayShifts();
    view.unmount();
    await renderSchedule();
    await expectFridayShifts();
    const requestedDates = transport.get.mock.calls.map(([, config]) => config.params.date);
    expect(new Set(requestedDates)).toEqual(
      new Set([
        '2026-11-30',
        '2026-12-01',
        '2026-12-02',
        '2026-12-03',
        '2026-12-04',
        '2026-12-05',
        '2026-12-06',
      ])
    );
  });

  it('keeps shifts visible when the staff directory denies access, and retries only the directory', async () => {
    staffDirectoryDenied = true;
    transport.get.mockImplementation((_path: string, { params }: { params: { date: string } }) => {
      const shifts =
        params.date === '2026-12-04'
          ? [{ id: '21', staffId: '31', date: params.date, startTime: '10:00', endTime: '14:00' }]
          : [];
      return okAsync({ shifts, total: shifts.length, limit: 50, offset: 0 });
    });
    await renderSchedule();
    expect(await screen.findByRole('button', { name: /Employee #31.*10:00.*14:00/ })).toBeVisible();
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent(hrStaff.restricted.title);
    expect(screen.getAllByRole('button', { name: '+ add shift' })[4]).toBeDisabled();

    staffDirectoryDenied = false;
    fireEvent.click(within(alert).getByRole('button', { name: hrCommon.retry }));
    expect(
      await screen.findByRole('button', { name: /Alex Reed.*10:00.*14:00.*Barista/ })
    ).toBeVisible();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    expect(screen.getAllByRole('button', { name: '+ add shift' })[4]).toBeEnabled();
    expect(transport.get).toHaveBeenCalledTimes(7);
  });

  it('submits one shift when save is activated twice while the first request is pending', async () => {
    transport.get.mockImplementation(() => okAsync({ shifts: [], total: 0, limit: 50, offset: 0 }));
    let finishSave = () => {};
    const saving = new Promise<void>((resolve) => {
      finishSave = resolve;
    });
    transport.post.mockReturnValue(ResultAsync.fromPromise(saving, () => new Error('Save failed')));
    await renderSchedule();
    const addShift = (await screen.findAllByRole('button', { name: '+ add shift' }))[4];
    await waitFor(() => expect(addShift).toBeEnabled());
    fireEvent.click(addShift);
    fireEvent.change(screen.getByRole('combobox'), { target: { value: '31' } });
    const save = screen.getByRole('button', { name: hrShifts.schedule.saveShift });
    act(() => {
      save.click();
      save.click();
    });
    await waitFor(() => expect(transport.post).toHaveBeenCalledTimes(1));
    expect(save).toBeDisabled();
    finishSave();
    await waitFor(() => expect(save).not.toBeInTheDocument());
  });

  it('shows the same attendance row in the daily shift list on its calendar date', async () => {
    transport.get.mockImplementation((_path: string, { params }: { params: { date?: string } }) => {
      const shifts =
        !params.date || params.date === '2026-12-04'
          ? [
              {
                id: '21',
                staffId: '31',
                date: '2026-12-04',
                startTime: '10:00',
                endTime: '14:00',
                status: 'in_progress',
              },
            ]
          : [];
      return okAsync({ shifts, total: shifts.length, limit: 50, offset: 0 });
    });
    await renderSchedule(<Shifts />);
    fireEvent.click(await screen.findByRole('button', { name: /Fri 4/ }));
    await waitFor(() => expect(screen.getByText('Alex Reed')).toBeVisible());
    expect(screen.getByText(/10:00.*14:00/)).toBeVisible();
    expect(screen.getByText(hrShifts.statuses.inProgress, { exact: true })).toBeVisible();
    fireEvent.click(screen.getByRole('button', { name: hrShifts.nextWeek }));
    await screen.findByRole('button', { name: /Fri 11/ });
    expect(screen.queryByText('Alex Reed')).not.toBeInTheDocument();
  });

  it('offers a retry when even one day fails', async () => {
    let offline = true;
    transport.get.mockImplementation((_path: string, { params }: { params: { date: string } }) =>
      offline && params.date === '2026-12-06'
        ? errAsync({ status: 503, message: 'Temporarily unavailable' })
        : okAsync({ shifts: [], total: 0, limit: 50, offset: 0 })
    );
    await renderSchedule();
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent(hrCommon.loadError);
    offline = false;
    fireEvent.click(within(alert).getByRole('button', { name: hrCommon.retry }));
    expect(await screen.findAllByRole('button', { name: '+ add shift' })).toHaveLength(7);
  });
});
