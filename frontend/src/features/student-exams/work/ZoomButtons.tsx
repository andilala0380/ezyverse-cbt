// Tombol A- / A / A+ (PRD STU-08; FE §11.6).
import { useTranslation } from "react-i18next";

import { type QuestionZoom, ZOOM_MAX, ZOOM_MIN } from "@/shared/lib/zoom";
import { Button } from "@/shared/ui/button";

export function ZoomButtons({ zoom }: { zoom: QuestionZoom }) {
  const { t } = useTranslation();
  const { scale } = zoom;
  const buttons = [
    {
      symbol: "A-",
      label: t("student_exams.zoom.smaller"),
      disabled: scale <= ZOOM_MIN,
      onClick: zoom.smaller,
    },
    { symbol: "A", label: t("student_exams.zoom.normal"), onClick: zoom.reset },
    {
      symbol: "A+",
      label: t("student_exams.zoom.larger"),
      disabled: scale >= ZOOM_MAX,
      onClick: zoom.larger,
    },
  ];
  return (
    <div role="group" aria-label={t("student_exams.zoom.label")} className="flex gap-1">
      {buttons.map(({ symbol, label, ...button }) => (
        <Button key={symbol} variant="outline" size="icon-lg" {...button}>
          {symbol}
          <span className="sr-only">{label}</span>
        </Button>
      ))}
      <span role="status" className="sr-only">
        {t("student_exams.zoom.current", { scale })}
      </span>
    </div>
  );
}
