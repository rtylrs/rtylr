import { beforeEach, describe, expect, it } from 'vitest';
import { makeTestJwt } from '../../../test/tokenHelper';
import { useEmployeeSessionStore, type Employee } from '../../stores/employeeSessionStore';
import { useUserStore } from '../../stores/userStore';
import { endPreviousPersonSession } from './previousPerson';

const token = (userId: number): string => makeTestJwt({ user_id: userId, business_id: 101 });

describe('a till opened after somebody else signed in to this browser', () => {
  beforeEach(() => {
    useUserStore.setState({ userId: '7' });
    useEmployeeSessionStore.setState({ employee: { id: '7', name: 'Sara' } as Employee, isActive: true });
  });

  it('asks for a PIN again', () => {
    endPreviousPersonSession(token(8));
    expect(useEmployeeSessionStore.getState()).toMatchObject({ employee: null, isActive: false });
    expect(useUserStore.getState().userId).toBe('8');
  });

  it('keeps the PIN sign-in of the same person', () => {
    endPreviousPersonSession(token(7));
    expect(useEmployeeSessionStore.getState().isActive).toBe(true);
  });

  it('keeps it when nobody is known from before, or no one is signed in', () => {
    endPreviousPersonSession(null);
    useUserStore.setState({ userId: null });
    endPreviousPersonSession(token(8));
    expect(useEmployeeSessionStore.getState().isActive).toBe(true);
  });
});
