/** Nilai dua desimal (Q-149 a): 66.666… → "66,67" (id) atau "66.67" (en). Dibulatkan hanya di tampilan. */
export function formatScore(score: number, language: string): string {
  return new Intl.NumberFormat(language === "en" ? "en-GB" : "id-ID", {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  }).format(score);
}
