// `SearchableSelect` (FE §16, PRD MST-05): combobox yang dapat dicari. Nilai yang tidak ada di
// daftar tetap tampil apa adanya. Opsi `allowCustom` menyusul bersama form yang membutuhkannya.
import { useTranslation } from "react-i18next";

import {
  Combobox,
  ComboboxContent,
  ComboboxEmpty,
  ComboboxInput,
  ComboboxItem,
  ComboboxList,
} from "@/shared/ui/combobox";
import type { Option } from "@/shared/ui/option-select";

export function SearchableSelect({
  id,
  options,
  value,
  onChange,
  placeholder,
  emptyText,
  disabled,
  invalid,
  label,
  className,
}: {
  id?: string;
  options: readonly Option[];
  value: string | null;
  onChange: (value: string | null) => void;
  placeholder?: string;
  emptyText: string;
  disabled?: boolean;
  invalid?: boolean;
  /** Nama aksesibel bila tidak ada `<Label htmlFor>`. */
  label?: string;
  className?: string;
}) {
  const { t } = useTranslation();
  const selected =
    value === null ? null : (options.find((o) => o.value === value) ?? { value, label: value });
  return (
    <Combobox
      items={options}
      value={selected}
      onValueChange={(next: Option | null) => onChange(next?.value ?? null)}
      itemToStringLabel={(option: Option) => option.label}
      isItemEqualToValue={(a: Option, b: Option) => a.value === b.value}
      disabled={disabled}
    >
      <ComboboxInput
        id={id}
        placeholder={placeholder}
        aria-invalid={invalid}
        aria-label={label}
        triggerLabel={t("common.select.show_options")}
        disabled={disabled}
        className={className}
      />
      <ComboboxContent>
        <ComboboxEmpty>{emptyText}</ComboboxEmpty>
        <ComboboxList>
          {(option: Option) => (
            <ComboboxItem key={option.value} value={option}>
              {option.label}
            </ComboboxItem>
          )}
        </ComboboxList>
      </ComboboxContent>
    </Combobox>
  );
}
