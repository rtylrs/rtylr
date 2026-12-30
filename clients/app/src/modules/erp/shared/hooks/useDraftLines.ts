import {
  useEffect,
  useRef,
  useState,
  type Dispatch,
  type RefObject,
  type SetStateAction,
} from 'react';
import { useTranslation } from 'react-i18next';
import { decimalSeparator } from '../../../../shared/lib/amountText';
import {
  isUnused,
  lineProblems,
  readLine,
  shownProblems,
  type LineState,
  type LineValues,
} from '../lib/draftLines';

export type LinesNotice = 'check' | 'checkCost';

export interface DraftLines<T> {
  lines: T[];
  setLines: Dispatch<SetStateAction<T[]>>;
  /** The decimal mark that the numbers of the lines are read with. */
  decimal: string;
  /** The numbers of a line that `check` returned. */
  read: (line: T) => { quantity: number; cost: number };
  /** Why the last try to save stopped, named after its message under `erp.lines`. */
  notice: LinesNotice | null;
  /** No line has been filled in at all. */
  empty: boolean;
  /** The lines to send, or null after marking what is missing and focusing the first field. */
  check: () => T[] | null;
  /** Whether a line is marked for having no cost. */
  asksCost: boolean;
  /** Puts a 0 the person can see in every blank cost. */
  fillCosts: () => void;
  /** Goes around the line fields, so the first marked one can be found. */
  linesRef: RefObject<HTMLDivElement | null>;
  /** Goes on the product search, if there is one. It takes focus when it left no product to choose. */
  searchRef: RefObject<HTMLInputElement | null>;
  /** Goes on the save button, which takes focus once the costs are filled. */
  submitRef: RefObject<HTMLButtonElement | null>;
}

/** The lines of an order or a transfer while they are typed, none of them dropped in silence. */
export function useDraftLines<T extends LineState>(
  initial: T[] | (() => T[]),
  valuesOf: (line: T) => LineValues,
  withZeroCost: (line: T) => T = (line) => line
): DraftLines<T> {
  const { i18n } = useTranslation();
  const decimal = decimalSeparator(i18n?.language ?? 'en');
  const [lines, setLinesState] = useState<T[]>(initial);
  const [notice, setNotice] = useState<LinesNotice | null>(null);
  const [stops, setStops] = useState(0);
  const linesRef = useRef<HTMLDivElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const submitRef = useRef<HTMLButtonElement>(null);

  // After the render that marks the fields.
  useEffect(() => {
    if (!stops) return;
    const first = linesRef.current?.querySelector<HTMLElement>('[data-problem]');
    (first?.matches(':disabled') ? searchRef.current : first)?.focus();
  }, [stops]);

  const setLines: DraftLines<T>['setLines'] = (next) => {
    setLinesState(next);
    setNotice(null);
  };

  return {
    lines,
    setLines,
    decimal,
    read: (line) => readLine(valuesOf(line), decimal),
    notice,
    empty: lines.every((line) => isUnused(valuesOf(line), line)),
    check: () => {
      const marked = lines.map((line) => ({
        ...line,
        asked: lineProblems(valuesOf(line), line, decimal),
      }));
      const problems = marked.flatMap((line) => line.asked);
      setLinesState(marked);
      if (problems.length === 0) {
        setNotice(null);
        return lines.filter((line) => !isUnused(valuesOf(line), line));
      }
      setNotice(problems.every((problem) => problem === 'cost') ? 'checkCost' : 'check');
      setStops((count) => count + 1);
      return null;
    },
    asksCost: lines.some((line) => shownProblems(valuesOf(line), line, decimal).includes('cost')),
    fillCosts: () => {
      setLines((prev) =>
        prev.map((line) =>
          lineProblems(valuesOf(line), line, decimal).includes('cost') ? withZeroCost(line) : line
        )
      );
      submitRef.current?.focus();
    },
    linesRef,
    searchRef,
    submitRef,
  };
}
