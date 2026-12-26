import { render } from '@testing-library/react';
import { expect, it } from 'vitest';
import { initTestI18n } from '../../testing/i18n';
import PasswordStrengthMeter from '../PasswordStrengthMeter';

it.each([
  ['en', 'Password strength:', ['Too short', 'Weak', 'Fair', 'Good', 'Strong']],
  ['fr', 'Robustesse du mot de passe :', ['Trop court', 'Faible', 'Moyenne', 'Bonne', 'Élevée']],
  ['ar', 'قوة كلمة المرور:', ['قصيرة جدًا', 'ضعيفة', 'متوسطة', 'جيدة', 'قوية']],
] as const)(
  'renders the %s caption and rating as the password changes',
  async (language, label, ratings) => {
    await initTestI18n(language);
    const { container, rerender } = render(<PasswordStrengthMeter password="" />);
    for (const [index, password] of [
      'abc',
      'abcdefgh',
      'Abcdefgh',
      'Abcdefg1',
      'Abcdefg1!',
    ].entries()) {
      rerender(<PasswordStrengthMeter password={password} />);
      expect(container).toHaveTextContent(`${label} ${ratings[index]}`);
    }
    rerender(<PasswordStrengthMeter password="Abcdefg1!" showLabel={false} />);
    expect(container).toHaveTextContent(/^$/);
  }
);
