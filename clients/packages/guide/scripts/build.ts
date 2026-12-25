// Command line entry for the guide build. Run through Node's type stripping.
import { buildGuide } from '../node/build.ts';

const { errors, warnings } = buildGuide();

for (const warning of warnings) process.stderr.write(`guide warning: ${warning}\n`);
for (const error of errors) process.stderr.write(`guide error: ${error}\n`);

if (errors.length) process.exitCode = 1;
