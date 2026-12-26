import path from 'node:path';
import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { createEffectiveAccess } from '../../../../../../test/effectiveAccess';
import { initTestI18nFrom } from '../../../../../../test/i18nTestInstance';
import { useUserStore } from '../../../../../shared/stores/userStore';
import type { SalesTask } from '../data/model';

type Saved = { onSuccess?: () => void };
const log = vi.hoisted(() => vi.fn());
const complete = vi.hoisted(() => vi.fn());
const open = vi.hoisted(() => ({ tasks: [] as unknown[], enabled: [] as unknown[] }));
vi.mock('../data/queries', () => ({
  useActivities: vi.fn(),
  useDeleteActivity: vi.fn(),
  useCreateTask: vi.fn(),
  useDeleteTask: () => ({ mutate: vi.fn() }),
  useLogActivity: () => ({ mutate: log, isPending: false }),
  useCompleteTask: () => ({ mutate: complete }),
  useTaskList: (_filters: unknown, size: number, enabled: boolean) => {
    open.enabled.push(enabled);
    return { data: enabled ? { pages: [{ tasks: open.tasks.slice(0, size) }] } : undefined };
  },
}));
vi.mock('./common', () => ({ DueDate: () => null }));

import { useFinishedCalls } from '../data/finishedCalls';
import { LogActivityPanel, TaskRow } from './Activity';
import { CallOutcomePrompt } from './CallOutcomePrompt';

const call: SalesTask = {
  id: '9',
  type: 'call',
  title: 'Call Ada',
  leadId: '41',
  dueDate: '2026-12-24',
};
const allow = (...permissions: string[]): void => {
  useUserStore.setState({
    user: {
      id: 7,
      effectiveAccess: createEffectiveAccess('crm', {
        permissions: permissions.map((p) => `crm:customers:${p}` as 'crm:customers:edit'),
      }),
    },
  });
};
const saved = (mutate: typeof log): void => (mutate.mock.lastCall?.[1] as Saved).onSuccess?.();
const button = (name: string) => screen.getByRole('button', { name });

const locales = path.resolve(__dirname, '../../../locales');
beforeAll(() => initTestI18nFrom(locales));
beforeEach(() => {
  vi.clearAllMocks();
  open.tasks = [];
  open.enabled = [];
  useFinishedCalls.setState({ calls: [] });
  allow('view', 'create', 'edit');
});

describe('task action permissions', () => {
  it.each([
    { permissions: ['view'], edit: false, remove: false },
    { permissions: ['view', 'edit'], edit: true, remove: false },
    { permissions: ['view', 'delete'], edit: false, remove: true },
  ])('matches the task API for $permissions', ({ permissions, edit, remove }) => {
    allow(...permissions);
    render(<TaskRow task={call} />);
    expect(Boolean(screen.queryByRole('button', { name: 'Edit task' }))).toBe(edit);
    expect(Boolean(screen.queryByRole('button', { name: 'Delete task' }))).toBe(remove);
  });
});

describe('finishing a call task in CRM', () => {
  const tick = (task: SalesTask): void => {
    render(
      <>
        <TaskRow task={task} />
        <CallOutcomePrompt />
      </>
    );
    fireEvent.click(screen.getByRole('checkbox'));
  };

  it('finishes the task first, then asks how the call went', async () => {
    tick(call);
    expect(complete).toHaveBeenCalledWith({ id: '9', done: true }, expect.anything());
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    React.act(() => saved(complete));
    expect(await screen.findByRole('dialog', { name: 'How did the call go?' })).toBeVisible();

    // It is this call and nothing else, so there is no other kind to pick.
    expect(screen.queryByRole('group', { name: 'Activity type' })).not.toBeInTheDocument();
    fireEvent.click(button('No answer'));
    fireEvent.click(button('Log call'));
    expect(log.mock.lastCall?.[0]).toMatchObject({
      leadId: '41',
      taskId: '9',
      type: 'call',
      outcome: 'no_answer',
    });
    React.act(() => saved(log));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('leaves the outcome empty when it is skipped', async () => {
    tick(call);
    React.act(() => saved(complete));
    fireEvent.click(await screen.findByRole('button', { name: 'Skip' }));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(log).not.toHaveBeenCalled();
  });

  it.each([
    ['without the permission to edit', call, ['view', 'create']],
    ['for an email', { ...call, type: 'email' }, ['edit']],
    ['without a lead or deal', { ...call, leadId: undefined }, ['edit']],
  ])('does not ask %s', (_name, task, permissions) => {
    allow(...permissions);
    tick(task);
    React.act(() => saved(complete));
    expect(useFinishedCalls.getState().calls).toEqual([]);
  });

  it('does not ask when a call is reopened', () => {
    tick({ ...call, completedAt: '1900000000' });
    expect(complete).toHaveBeenCalledWith({ id: '9', done: false }, undefined);
  });

  it.each([
    ['en', 'Already logged this call? Choose Skip.', 'Skip'],
    ['ar', 'هل سجّلت هذه المكالمة من قبل؟ اختر «تخطٍّ».', 'تخطٍّ'],
    ['fr', 'Vous avez déjà noté cet appel ? Choisissez « Passer ».', 'Passer'],
  ])('says to skip a call that was logged before: %s', async (lang, line, skip) => {
    await initTestI18nFrom(locales, lang);
    try {
      useFinishedCalls.setState({ calls: [{ taskId: '9', leadId: '41' }] });
      render(<CallOutcomePrompt />);
      expect(await screen.findByText(line)).toBeVisible();
      expect(button(skip)).toBeVisible();
    } finally {
      await initTestI18nFrom(locales);
    }
  });

  it('offers the next follow-up only to somebody who may add one', async () => {
    allow('view', 'edit');
    useFinishedCalls.setState({ calls: [{ taskId: '9', leadId: '41' }] });
    render(<CallOutcomePrompt />);
    await screen.findByRole('dialog');
    expect(screen.queryByLabelText('Follow up')).not.toBeInTheDocument();
  });
});

describe('logging a call on a lead or deal', () => {
  const finishes = () => screen.queryByRole('combobox', { name: 'Finishes' });
  const save = (): Record<string, unknown> => {
    fireEvent.click(button('Connected'));
    fireEvent.click(button('Log call'));
    return log.mock.lastCall?.[0] as Record<string, unknown>;
  };

  beforeEach(() => {
    open.tasks = [call, { ...call, id: '10', type: 'email', title: 'Send the quote' }];
  });

  it('can name the open call task it finishes', () => {
    render(<LogActivityPanel subject={{ leadId: '41' }} />);
    const options = [...(finishes() as HTMLSelectElement).options].map((o) => o.text);
    expect(options).toEqual(['No task', 'Call Ada · Dec 24']);
    expect(save().taskId).toBeUndefined();
    fireEvent.change(finishes() as HTMLSelectElement, { target: { value: '9' } });
    expect(save()).toMatchObject({ leadId: '41', taskId: '9' });
    React.act(() => saved(log));
    expect(finishes()).toHaveValue('');
  });

  it('offers a call that comes after many other open tasks', () => {
    const others = Array.from({ length: 30 }, (_, i) => ({
      ...call,
      id: `${100 + i}`,
      type: 'todo',
    }));
    open.tasks = [...others, call];
    render(<LogActivityPanel subject={{ leadId: '41' }} />);
    fireEvent.change(finishes()!, { target: { value: '9' } });
    expect(save()).toMatchObject({ taskId: '9' });
  });

  it('only finishes a task with a call', () => {
    render(<LogActivityPanel subject={{ leadId: '41' }} />);
    fireEvent.change(finishes() as HTMLSelectElement, { target: { value: '9' } });
    fireEvent.click(button('Email'));
    expect(finishes()).not.toBeInTheDocument();
    fireEvent.click(button('Log email'));
    expect(log.mock.lastCall?.[0]).toMatchObject({ type: 'email', taskId: undefined });
  });

  it('is not offered without the permission to edit', () => {
    allow('view', 'create');
    render(<LogActivityPanel subject={{ leadId: '41' }} />);
    expect(finishes()).not.toBeInTheDocument();
    expect(open.enabled).toEqual([false]);
    expect(save().taskId).toBeUndefined();
  });
});
