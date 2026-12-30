import {
  OTHER_REASON,
  choiceReady,
  type ReasonChoice,
} from '../../../shared/services/reasons/reasonChoice';

/** The server's limit on a rejection's reason, in characters. */
export const MAX_REJECT_REASON = 255;

/**
 * The reason and the note as one text, the way the server keeps them. A listed
 * reason goes as its code, so every reader sees it in their own language.
 */
export function rejectReason(choice: ReasonChoice): string {
  const note = choice.note.trim();
  if (choice.reason === OTHER_REASON) return note;
  return note ? `${choice.reason}: ${note}` : choice.reason;
}

export const isTooLong = (reason: string): boolean => [...reason].length > MAX_REJECT_REASON;

export const canReject = (choice: ReasonChoice): boolean =>
  choiceReady(choice) && !isTooLong(rejectReason(choice));
