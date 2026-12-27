/** Operation-level hints emitted by the TypeSpec UI metadata generator. */
export type OperationHints = {
  readonly label: string;
  readonly titleField: string | null;
  readonly columns: readonly string[];
};

type OperationName<Client> = {
  [K in keyof Client]: Client[K] extends (...args: never[]) => Promise<unknown> ? K : never;
}[keyof Client] & string;

/**
 * Bind a trusted contract operation once, outside React render. Pass only the
 * resulting operation to a screen, not the whole client or a transport.
 * `service` is the fully qualified TypeSpec interface, e.g. erp.product.v1.ProductService.
 * Authorization and confirmations belong to the host and the server.
 */
export function bindServiceOperation<Client extends object, Name extends OperationName<Client>>(
  client: Client,
  service: string,
  name: Name,
  metadata: Readonly<Record<string, OperationHints>> = {}
) {
  const method = client[name];
  if (typeof method !== 'function' || Object.prototype.hasOwnProperty.call(Object.prototype, name)) {
    throw new TypeError(`Unknown service operation: ${name}`);
  }
  const key = `${service}.${name}`;
  return {
    key,
    hints: Object.prototype.hasOwnProperty.call(metadata, key) ? metadata[key] : undefined,
    // Binding preserves generated request, options, return and error behavior.
    execute: method.bind(client) as Client[Name],
  } as const;
}
