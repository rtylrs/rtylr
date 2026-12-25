import path from 'node:path';
import { fileURLToPath } from 'node:url';

// The site reads its files from process.cwd(), which Next sets to this folder.
// Vitest runs from the repository root.
const docsDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
process.cwd = () => docsDir;
