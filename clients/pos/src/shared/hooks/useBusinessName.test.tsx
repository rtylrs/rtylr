import { cleanup, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, expect, it } from 'vitest';
import { useSettingsStore } from '../stores/settingsStore';
import { useUserStore } from '../stores/userStore';
import { useBusinessName } from './useBusinessName';

const shownName = () => renderHook(() => useBusinessName()).result.current;

beforeEach(() => {
  useSettingsStore.getState().reset();
  useUserStore.setState({ businessId: '7', businessProfile: { id: '7', accountName: 'Voxire' } });
});

afterEach(() => cleanup());

it('uses the workspace name while nobody set another one', () => {
  expect(shownName()).toBe('Voxire');
});

it('keeps the name typed on the till', () => {
  useSettingsStore.getState().setBusiness({ name: ' Voxire Cafe ' });
  expect(shownName()).toBe('Voxire Cafe');
});

it('prefers the site name over the workspace name', () => {
  useUserStore.setState({
    businessProfile: { id: '7', name: 'Voxire Cafe', accountName: 'Voxire' },
  });
  expect(shownName()).toBe('Voxire Cafe');
});

it('never shows the name of another workspace', () => {
  useUserStore.setState({ businessId: '8' });
  expect(shownName()).toBeUndefined();
});

it('has no name to show while the till knows none', () => {
  useUserStore.setState({ businessProfile: null });
  expect(shownName()).toBeUndefined();
});
