import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeAll, expect, it, vi } from 'vitest';
import type { PermissionKey } from '@voxire/types';

vi.mock('./FormFieldsEditor', () => ({ default: () => null }));

import CareerEditor from './CareerEditor';
import { initTestI18n } from '../../shared/testing/i18n';
import { useUserStore } from '../../../../shared/stores/userStore';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';

beforeAll(async () => {
  await initTestI18n('en');
});

function openAs(permissions: PermissionKey[]) {
  useUserStore.setState({
    user: { effectiveAccess: createEffectiveAccess('recruit', { permissions }) },
  });
  const onSave = vi.fn();
  render(<CareerEditor onClose={vi.fn()} onSave={onSave} />);
  return onSave;
}

function fillAndSave(): void {
  fireEvent.change(screen.getByLabelText(/^Title/), { target: { value: 'Barista' } });
  fireEvent.change(screen.getByLabelText(/^Role description/), { target: { value: 'Coffee' } });
  fireEvent.click(screen.getByRole('button', { name: 'Create role' }));
}

it('tells a recruiter that the posting is saved as a draft', () => {
  const onSave = openAs(['recruit:jobs:view', 'recruit:jobs:create']);
  expect(screen.queryByRole('checkbox')).not.toBeInTheDocument();
  expect(screen.getByText(/saved as a draft/i)).toBeInTheDocument();
  fillAndSave();
  expect(onSave).toHaveBeenCalledWith(
    expect.objectContaining({ title: 'Barista', isPublished: false })
  );
});

it('lets a recruit manager publish from the form', () => {
  const onSave = openAs(['recruit:jobs:view', 'recruit:jobs:manage', 'recruit:jobs:publish']);
  expect(screen.queryByText(/saved as a draft/i)).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole('checkbox'));
  fillAndSave();
  expect(onSave).toHaveBeenCalledWith(expect.objectContaining({ isPublished: true }));
});
