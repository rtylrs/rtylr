import { useEffect, useMemo, useState } from 'react';
import { Button, type OperationHints, type ServiceScreens } from '@voxire/ui';

type Read<Input, Output> = {
  readonly key: string;
  readonly hints: OperationHints | undefined;
  execute: (request: Input) => Promise<Output>;
};

type Labels = {
  loading: string;
  empty: string;
  failed: string;
  back: string;
  open: string;
  label: (key: string) => string;
};

type Props<Input> = {
  /** Keep request and scope references stable until the read should refresh. */
  request: Input;
  /** Include the current tenant, user and authorization version. */
  scope: readonly (string | number)[];
  labels: Labels;
};

function value(row: object, field: string | null) {
  if (!field || !Object.prototype.hasOwnProperty.call(row, field)) return '';
  const cell: unknown = Reflect.get(row, field);
  return typeof cell === 'string' || typeof cell === 'number' || typeof cell === 'boolean'
    ? String(cell)
    : '';
}

type ReadState<Output> =
  | { status: 'pending' }
  | { status: 'error' }
  | { status: 'success'; data: Output };

function useRead<Input, Output>(
  operation: Read<Input, Output>,
  { request, scope }: Props<Input>
): ReadState<Output> {
  // A new identity hides old data during render, before effect cleanup runs.
  const read = useMemo(() => () => operation.execute(request), [operation, request, scope]);
  const [result, setResult] = useState<{ read: typeof read; state: ReadState<Output> }>();

  useEffect(() => {
    let active = true;
    setResult(undefined);
    async function load() {
      try {
        const data = await read();
        if (active) setResult({ read, state: { status: 'success', data } });
      } catch {
        if (active) setResult({ read, state: { status: 'error' } });
      }
    }
    void load();
    return () => {
      active = false;
    };
  }, [read]);

  return result?.read === read ? result.state : { status: 'pending' };
}

/** Register once, inside the host's allowed operation set. Routing stays with the host. */
export function createReadScreens<ListInput, ListOutput, GetInput, GetOutput, Row extends object>(
  list: Read<ListInput, ListOutput>,
  get: Read<GetInput, GetOutput>,
  selectors: {
    rows: (response: ListOutput) => readonly Row[] | undefined;
    detail: (response: GetOutput) => object | undefined;
    identify: (row: Row) => string | number;
    request: (row: Row) => GetInput;
  }
): ServiceScreens<{
  list: Props<ListInput> & { open: (request: GetInput) => void };
  detail: Props<GetInput> & { back: () => void };
}> {
  const table = list.hints;
  const record = get.hints;
  if (!table || !record) throw new Error(`Missing UI metadata: ${list.key}, ${get.key}`);

  return {
    list: function List(props) {
      const query = useRead(list, props);
      const { labels } = props;
      if (query.status === 'error') return <p role="alert">{labels.failed}</p>;
      if (query.status === 'pending') return <p role="status">{labels.loading}</p>;
      const rows = selectors.rows(query.data);
      if (!rows?.length) return <p role="status">{labels.empty}</p>;
      return (
        <div className="overflow-x-auto">
          <table className="w-full text-start text-sm">
            <caption className="py-3 text-start font-semibold">{labels.label(table.label)}</caption>
            <thead>
              <tr>
                {table.columns.map((field) => (
                  <th key={field} scope="col" className="p-2 text-start">{labels.label(field)}</th>
                ))}
                <th scope="col" className="p-2 text-end">{labels.open}</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((row) => (
                <tr key={selectors.identify(row)} className="border-t border-border">
                  {table.columns.map((field) => (
                    <td key={field} className="p-2 [overflow-wrap:anywhere]">{value(row, field)}</td>
                  ))}
                  <td className="p-2 text-end">
                    <Button
                      type="button"
                      variant="outline"
                      aria-label={`${labels.open} ${value(row, table.titleField) || selectors.identify(row)}`}
                      onClick={() => props.open(selectors.request(row))}
                    >
                      {labels.open}
                    </Button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      );
    },
    detail: function Detail(props) {
      const query = useRead(get, props);
      const { labels } = props;
      const row = query.status === 'success' ? selectors.detail(query.data) : undefined;
      return (
        <section className="space-y-3 [overflow-wrap:anywhere]">
          <Button type="button" variant="outline" onClick={props.back}>{labels.back}</Button>
          {query.status === 'error' ? (
            <p role="alert">{labels.failed}</p>
          ) : query.status === 'pending' ? (
            <p role="status">{labels.loading}</p>
          ) : !row ? (
            <p role="status">{labels.empty}</p>
          ) : (
            <>
              <h2 className="text-lg font-semibold">
                {value(row, record.titleField) || labels.label(record.label)}
              </h2>
              <dl className="divide-y divide-border">
                {record.columns.map((field) => (
                  <div key={field} className="grid grid-cols-2 gap-3 py-2">
                    <dt className="font-medium">{labels.label(field)}</dt>
                    <dd>{value(row, field)}</dd>
                  </div>
                ))}
              </dl>
            </>
          )}
        </section>
      );
    },
  };
}
