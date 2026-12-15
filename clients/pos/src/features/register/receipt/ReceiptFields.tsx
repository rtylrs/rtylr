import React, { useEffect, useId, useMemo, useRef } from "react";
import { Camera, X } from "lucide-react";
import { useTranslation } from "react-i18next";

export interface ReceiptValue {
  photo: File | null;
  referenceNumber: string;
  receiptName: string;
  description: string;
}

export const EMPTY_RECEIPT: ReceiptValue = {
  photo: null,
  referenceNumber: "",
  receiptName: "",
  description: "",
};

/** Phone photos are large; anything bigger than this is refused before it is kept. */
export const MAX_RECEIPT_PHOTO_BYTES = 10 * 1024 * 1024;

interface ReceiptFieldsProps {
  value: ReceiptValue;
  onChange: (value: ReceiptValue) => void;
  onPhotoRefused: (reason: "type" | "size") => void;
}

const inputClass =
  "w-full h-12 px-3 rounded-lg bg-white/8 border border-pos-border text-pos-text text-base outline-none focus:border-pos-text";

/**
 * The receipt is optional (decision 4): a photo from the camera or a file, or
 * the paper's reference number, who issued it and what it was for.
 */
const ReceiptFields: React.FC<ReceiptFieldsProps> = ({
  value,
  onChange,
  onPhotoRefused,
}) => {
  const { t } = useTranslation();
  const id = useId();
  const fileInput = useRef<HTMLInputElement>(null);
  const preview = useMemo(
    () =>
      value.photo && typeof URL.createObjectURL === "function"
        ? URL.createObjectURL(value.photo)
        : null,
    [value.photo],
  );
  useEffect(
    () => () => {
      if (preview) URL.revokeObjectURL(preview);
    },
    [preview],
  );

  const pick = (event: React.ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0] ?? null;
    event.target.value = "";
    if (!file) return;
    if (!file.type.startsWith("image/")) {
      onPhotoRefused("type");
      return;
    }
    if (file.size > MAX_RECEIPT_PHOTO_BYTES) {
      onPhotoRefused("size");
      return;
    }
    onChange({ ...value, photo: file });
  };

  return (
    <fieldset className="space-y-3 rounded-lg border border-pos-border p-3">
      <legend className="px-1 text-xs text-pos-muted uppercase">
        {t("register.receipt.title")}
      </legend>
      {value.photo ? (
        <div className="flex items-center gap-3">
          {preview && (
            <img
              src={preview}
              alt={t("register.receipt.photoAlt")}
              className="h-16 w-16 shrink-0 rounded-lg object-cover border border-pos-border"
            />
          )}
          <span
            className="min-w-0 flex-1 truncate text-sm text-pos-text"
            dir="auto"
          >
            {value.photo.name}
          </span>
          <button
            type="button"
            onClick={() => onChange({ ...value, photo: null })}
            className="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg bg-white/8 text-pos-text"
            aria-label={t("register.receipt.removePhoto")}
          >
            <X className="h-5 w-5" aria-hidden="true" />
          </button>
        </div>
      ) : (
        <button
          type="button"
          onClick={() => fileInput.current?.click()}
          className="flex h-12 w-full items-center justify-center gap-2 rounded-lg border border-dashed border-pos-border text-sm font-semibold text-pos-text"
        >
          <Camera className="h-5 w-5" aria-hidden="true" />
          {t("register.receipt.addPhoto")}
        </button>
      )}
      <input
        ref={fileInput}
        type="file"
        accept="image/*"
        capture="environment"
        className="hidden"
        onChange={pick}
        data-testid="register-receipt-photo"
      />
      <p className="text-xs text-pos-muted">
        {t("register.receipt.photoHint")}
      </p>
      <div className="grid gap-3 md:grid-cols-2">
        <div className="space-y-1.5">
          <label
            htmlFor={`${id}-reference`}
            className="block text-xs text-pos-muted uppercase"
          >
            {t("register.receipt.referenceNumber")}
          </label>
          <input
            id={`${id}-reference`}
            value={value.referenceNumber}
            onChange={(e) =>
              onChange({ ...value, referenceNumber: e.target.value })
            }
            maxLength={100}
            dir="ltr"
            className={inputClass}
          />
        </div>
        <div className="space-y-1.5">
          <label
            htmlFor={`${id}-name`}
            className="block text-xs text-pos-muted uppercase"
          >
            {t("register.receipt.receiptName")}
          </label>
          <input
            id={`${id}-name`}
            value={value.receiptName}
            onChange={(e) =>
              onChange({ ...value, receiptName: e.target.value })
            }
            maxLength={255}
            className={inputClass}
          />
        </div>
      </div>
      <div className="space-y-1.5">
        <label
          htmlFor={`${id}-description`}
          className="block text-xs text-pos-muted uppercase"
        >
          {t("register.receipt.description")}
        </label>
        <textarea
          id={`${id}-description`}
          value={value.description}
          onChange={(e) => onChange({ ...value, description: e.target.value })}
          maxLength={2000}
          rows={2}
          className="w-full px-3 py-2 rounded-lg bg-white/8 border border-pos-border text-pos-text text-base outline-none focus:border-pos-text"
        />
      </div>
    </fieldset>
  );
};

export default ReceiptFields;
