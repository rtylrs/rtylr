import {
  OTHER_REASON,
  builtInReasonKey,
  choiceReady,
  type ReasonChoice,
} from '../../../shared/services/reasons/reasonChoice';

/** The server's limit on a rejection's reason, in characters. */
export const MAX_REJECT_REASON = 255;

/**
 * The reason and the note as one text. Finance keeps a rejection's reason in
 * words, not as a code, so it is written in the manager's language.
 */
export function rejectReason(choice: ReasonChoice, t: (key: string) => string): string {
  const note = choice.note.trim();
  if (choice.reason === OTHER_REASON) return note;
  const key = builtInReasonKey('correction', choice.reason);
  const reason = key ? t(key) : choice.reason;
  return note ? `${reason}: ${note}` : reason;
}

export const isTooLong = (reason: string): boolean => [...reason].length > MAX_REJECT_REASON;

export const canReject = (choice: ReasonChoice, t: (key: string) => string): boolean =>
  choiceReady(choice) && !isTooLong(rejectReason(choice, t));
