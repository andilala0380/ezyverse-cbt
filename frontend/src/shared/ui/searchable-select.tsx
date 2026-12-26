// `SearchableSelect` (FE §16, PRD MST-05): combobox yang dapat dicari. Nilai yang tidak ada di
// daftar tetap tampil apa adanya. Dengan `allowCustom`, teks yang tidak ada di daftar dapat dipilih
// lewat *Gunakan "…"*; `onChange` lalu menerima teks itu. Enter di kotak cari tidak mengirim form.
import { Combobox as ComboboxPrimitive } from "@base-ui/react/combobox";
import { useMemo, useState } from "react";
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

type Item = Option & { custom?: boolean };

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
  describedBy,
  required,
  allowCustom = false,
  clearable = false,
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
  describedBy?: string;
  required?: boolean;
  allowCustom?: boolean;
  /** Tombol untuk mengosongkan pilihan. */
  clearable?: boolean;
  className?: string;
}) {
  const { t } = useTranslation();
  const [text, setText] = useState("");
  const { contains } = ComboboxPrimitive.useFilter();
  // Base UI mengembalikan teks yang sedang diketik ke nilai terpilih setiap kali `items` berganti
  // referensi, sehingga daftar hanya diganti bila isinya berubah.
  const optionsKey = JSON.stringify(options);
  const items = useMemo(() => JSON.parse(optionsKey) as Item[], [optionsKey]);
  const selected: Item | null =
    value === null ? null : (options.find((o) => o.value === value) ?? { value, label: value });
  const typed = text.trim();
  const isKnown = options.some((o) => o.label.toLowerCase() === typed.toLowerCase());
  const matches = typed === selected?.label ? items : items.filter((o) => contains(o.label, typed));
  const withCustom =
    typed && !isKnown ? [...matches, { value: typed, label: typed, custom: true }] : matches;
  return (
    <Combobox
      items={items}
      filteredItems={allowCustom ? withCustom : undefined}
      value={selected}
      onValueChange={(next: Item | null) => onChange(next?.value ?? null)}
      onInputValueChange={setText}
      itemToStringLabel={(option: Item) => option.label}
      isItemEqualToValue={(a: Item, b: Item) => a.value === b.value}
      disabled={disabled}
    >
      <ComboboxInput
        id={id}
        placeholder={placeholder}
        aria-invalid={invalid}
        aria-label={label}
        aria-describedby={describedBy}
        aria-required={required}
        triggerLabel={t("common.select.show_options")}
        showClear={clearable && value !== null}
        clearLabel={t("common.select.clear")}
        disabled={disabled}
        className={className}
        onKeyDown={(event) => {
          if (event.key === "Enter") event.preventDefault();
        }}
      />
      <ComboboxContent>
        <ComboboxEmpty>{emptyText}</ComboboxEmpty>
        <ComboboxList aria-label={label ?? t("common.select.options")}>
          {(option: Item) => (
            <ComboboxItem key={option.value} value={option}>
              {option.custom ? t("common.select.use_custom", { text: option.label }) : option.label}
            </ComboboxItem>
          )}
        </ComboboxList>
      </ComboboxContent>
    </Combobox>
  );
}
