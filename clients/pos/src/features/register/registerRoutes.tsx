import React from 'react';
import { Navigate } from 'react-router-dom';
import { FLAG_KEYS, useFeatureFlag } from '@voxire/config';

const Register = React.lazy(() => import('./index'));
const CashDrop = React.lazy(() => import('../cash-drop'));

/**
 * The Register replaces the Cash screen only for businesses with the POS
 * Register flag on. Each path sends the till to the screen its business has,
 * so neither a bookmark nor a stale link leaves it without a way to record a
 * drop or a paid out.
 */
export const RegisterRoute: React.FC = () =>
  useFeatureFlag(FLAG_KEYS.APP_POS_REGISTER) ? <Register /> : <Navigate to="/cash-drop" replace />;

export const CashDropRoute: React.FC = () =>
  useFeatureFlag(FLAG_KEYS.APP_POS_REGISTER) ? <Navigate to="/register" replace /> : <CashDrop />;
