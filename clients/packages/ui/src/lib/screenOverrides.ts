import type { ComponentType } from 'react';

/** Each generated screen supplies its own props, including any bound actions. */
export type ServiceScreens<Props extends object> = {
  [Screen in keyof Props]: ComponentType<Props[Screen]>;
};

/**
 * Compose one service's screen map at registration time, before mounting routes.
 * Only replace the presentation inside the existing permission and data boundary.
 * The generated map determines the valid screen names and prop contracts.
 *
 * const screens = withScreenOverrides(generated, { detail: CustomDetail });
 */
export function withScreenOverrides<Props extends object>(
  generated: ServiceScreens<Props>,
  overrides: Partial<ServiceScreens<NoInfer<Props>>>
): ServiceScreens<Props> {
  const screens = { ...generated };
  for (const key in generated) {
    if (
      Object.prototype.hasOwnProperty.call(generated, key) &&
      Object.prototype.hasOwnProperty.call(overrides, key)
    ) {
      screens[key] = overrides[key] ?? generated[key];
    }
  }
  return screens;
}
