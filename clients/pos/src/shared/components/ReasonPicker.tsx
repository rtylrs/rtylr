import React, { useId } from "react";
import { useTranslation } from "react-i18next";
import {
  MAX_NOTE_LENGTH,
  builtInReasonKey,
  needsNote,
  reasonOptions,
  type ReasonChoice,
  type ReasonKind,
  type ReasonOption,
} from "../services/reasons/reasonChoice";
import { useReasonList } from "../services/reasons/useReasonList";

interface ReasonPickerProps {
  kind: ReasonKind;
  value: ReasonChoice;
  onChange: (next: ReasonChoice) => void;
  disabled?: boolean;
}

/**
 * The owner's reasons for kind, with Other last, and a note. The cashier must
 * pick one; with Other the note is required. A list read earlier is kept when
 * a later read fails; with no list at all only Other is offered, so the change
 * is never blocked on the network.
 */
const ReasonPicker: React.FC<ReasonPickerProps> = ({
  kind,
  value,
  onChange,
  disabled = false,
}) => {
  const { t } = useTranslation();
  const { list, loading, failed } = useReasonList(kind);
  const id = useId();
  const noteId = `${id}-note`;
  const hintId = `${id}-hint`;
  const required = needsNote(value);

  const nameOf = (option: ReasonOption): string => {
    if (option.label) return option.label;
    const key = builtInReasonKey(kind, option.value);
    return key ? t(key) : option.value;
  };

  return (
    <div className="space-y-3">
      <fieldset disabled={disabled} className="space-y-2">
        <legend className="text-xs text-pos-muted mb-1">
          {t("reasons.pick")}
        </legend>
        {loading ? (
          <p role="status" className="text-sm text-pos-muted">
            {t("reasons.loading")}
          </p>
        ) : (
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            {reasonOptions(list).map((option) => {
              const picked = value.reason === option.value;
              return (
                <label
                  key={option.value}
                  className={`flex min-h-12 cursor-pointer items-center gap-3 rounded-lg px-4 py-2 text-base font-medium ${
                    picked
                      ? "bg-pos-text text-pos-bg"
                      : "bg-white/8 text-pos-text"
                  }`}
                >
                  <input
                    type="radio"
                    name={`${id}-reason`}
                    value={option.value}
                    checked={picked}
                    onChange={() =>
                      onChange({ ...value, reason: option.value })
                    }
                    className="size-5 shrink-0"
                  />
                  <span className="min-w-0 break-words">{nameOf(option)}</span>
                </label>
              );
            })}
          </div>
        )}
        {failed && !list ? (
          <p role="alert" className="text-sm text-pos-muted">
            {t("reasons.loadFailed")}
          </p>
        ) : null}
      </fieldset>
      <div className="space-y-1">
        <label htmlFor={noteId} className="text-xs text-pos-muted">
          {required ? t("reasons.noteRequired") : t("reasons.note")}
        </label>
        <textarea
          id={noteId}
          value={value.note}
          onChange={(event) => onChange({ ...value, note: event.target.value })}
          maxLength={MAX_NOTE_LENGTH}
          rows={2}
          required={required}
          aria-required={required}
          aria-describedby={hintId}
          disabled={disabled}
          className="w-full min-h-12 px-4 py-3 rounded-lg bg-white/8 border border-pos-border text-pos-text text-base outline-none focus:border-white/25"
        />
        <p id={hintId} className="text-[11px] text-pos-muted">
          {required ? t("reasons.otherHint") : t("reasons.noteHint")}
        </p>
      </div>
    </div>
  );
};

export default ReasonPicker;
