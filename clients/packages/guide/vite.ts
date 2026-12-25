import { sep } from 'node:path';
import type { Plugin } from 'vite';
import { buildGuide, contentDir } from './node/build.ts';

const errorText = (errors: string[]): string => `guide content errors:\n${errors.join('\n')}`;

/** Generates the guide catalogue for dev, build and test runs. */
export function guideContent(): Plugin {
  return {
    name: 'voxire-guide-content',
    buildStart() {
      const { errors, warnings } = buildGuide();
      for (const warning of warnings) this.warn(warning);
      if (errors.length) this.error(errorText(errors));
    },
    configureServer(server) {
      const { logger } = server.config;
      server.watcher.add(contentDir);
      server.watcher.on('all', (_event, path) => {
        if (!path.startsWith(`${contentDir}${sep}`)) return;
        const { errors, warnings } = buildGuide();
        for (const warning of warnings) logger.warn(`guide warning: ${warning}`);
        if (errors.length) logger.error(errorText(errors));
      });
    },
  };
}
