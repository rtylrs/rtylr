import { mkdir, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import {
  compile, getNamespaceFullName, isArrayModelType, navigateProgram, NodeHost,
} from '@typespec/compiler';

function label(name) {
  const words = name.replace(/_/g, ' ').replace(/([a-z0-9])([A-Z])/g, '$1 $2');
  return words.charAt(0).toUpperCase() + words.slice(1);
}

function recordFor(program, response, list) {
  if (response.kind !== 'Model') return;
  if (isArrayModelType(program, response)) return response.indexer.value;
  const models = [...response.properties.values()]
    .map(field => field.type)
    .filter(type => type.kind === 'Model' && isArrayModelType(program, type) === list);
  if (list) return models.length === 1 ? models[0].indexer.value : undefined;
  if (response.properties.size === 1 && models.length === 1) return models[0];
  return response;
}

export async function readMetadata(entry) {
  const program = await compile(NodeHost, resolve(entry), { noEmit: true });
  if (program.hasError()) throw new Error(program.diagnostics.map(d => d.message).join('\n'));
  const result = {};
  navigateProgram(program, {
    operation(op) {
      if (!op.interface || !/^(list|get)[A-Z]/.test(op.name)) return;
      const name = [getNamespaceFullName(op.interface.namespace), op.interface.name, op.name]
        .filter(Boolean).join('.');
      const hints = new Map();
      for (const { definition, args } of op.decorators) {
        if (definition?.name !== '@meta' || getNamespaceFullName(definition.namespace) !== 'Onkt') continue;
        const [key, value] = args.map(arg => arg.jsValue);
        if (!['ui.label', 'ui.titleField', 'ui.columns'].includes(key)) continue;
        if (hints.has(key) || !value.trim()) throw new Error(`${name}: invalid or duplicate ${key}`);
        hints.set(key, value.trim());
      }
      const record = recordFor(program, op.returnType, op.name.startsWith('list'));
      if (record?.kind !== 'Model') {
        if (hints.size) throw new Error(`${name}: no unambiguous record model`);
        return;
      }
      const fields = new Map();
      for (let model = record; model; model = model.baseModel) {
        for (const [key, field] of model.properties) {
          if (field.type.kind === 'Scalar' || field.type.kind === 'Enum') {
            fields.set(key, key.replace(/_([a-z0-9])/g, (_, c) => c.toUpperCase()));
          }
        }
      }
      const fieldName = key => {
        if (!fields.has(key)) throw new Error(`${name}: unknown or non-scalar field ${key}`);
        return fields.get(key);
      };
      const defaults = ['id', 'name', 'title', 'status'].filter(key => fields.has(key));
      const title = hints.get('ui.titleField') ?? ['name', 'title', 'id'].find(key => fields.has(key));
      const columns = hints.has('ui.columns')
        ? hints.get('ui.columns').split(',').map(key => fieldName(key.trim()))
        : defaults.map(fieldName);
      if (new Set(columns).size !== columns.length) throw new Error(`${name}: duplicate column`);
      result[name] = {
        label: hints.get('ui.label') ?? label(op.name.replace(/^(list|get)/, '')),
        titleField: title ? fieldName(title) : null,
        columns,
      };
    },
  });
  return result;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const metadata = await readMetadata('api/main.tsp');
  await mkdir('gen/ts/ui', { recursive: true });
  await writeFile('gen/ts/ui/metadata.ts', `export const uiMetadata = ${JSON.stringify(metadata, null, 2)} as const;\n`);
}
