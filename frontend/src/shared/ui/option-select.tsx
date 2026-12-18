// Pilihan tetap yang pendek (status, jenjang, zona waktu, jumlah baris) di atas `Select` Base UI.
// Daftar panjang yang perlu dicari memakai `SearchableSelect`.
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/shared/ui/select";

export type Option = { value: string; label: string };

export function OptionSelect({
  id,
  options,
  value,
  onChange,
  placeholder,
  disabled,
  invalid,
  label,
  className,
}: {
  id?: string;
  options: readonly Option[];
  value: string | null;
  onChange: (value: string) => void;
  placeholder?: string;
  disabled?: boolean;
  invalid?: boolean;
  /** Nama aksesibel bila tidak ada `<Label htmlFor>`. */
  label?: string;
  className?: string;
}) {
  return (
    <Select
      items={options}
      value={value}
      onValueChange={(next) => {
        if (typeof next === "string") onChange(next);
      }}
      disabled={disabled}
    >
      <SelectTrigger id={id} aria-invalid={invalid} aria-label={label} className={className}>
        <SelectValue placeholder={placeholder} />
      </SelectTrigger>
      <SelectContent>
        {options.map((option) => (
          <SelectItem key={option.value} value={option.value}>
            {option.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
