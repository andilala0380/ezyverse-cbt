// Dialog *Buka Semua Blokir* dan *Paksa Kumpul* massal (PRD PRC-05, PRC-07; Q-170; FE §17): memilih
// siswa, konfirmasi kedua, lalu hasil beserta nama dan alasan yang dilewati. Daftarnya mengikuti
// event: siswa yang statusnya berubah hilang dari daftar dan tidak ikut dikirim.
import { memo, useCallback, useState } from "react";
import { useTranslation } from "react-i18next";

import { useBatches } from "@/shared/lib/use-batches";
import { BatchProgressView, BulkResultView } from "@/shared/ui/bulk-action-dialog";
import { SelectAllButton, useSelection } from "@/shared/ui/bulk-select";
import { Button } from "@/shared/ui/button";
import { Checkbox } from "@/shared/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";
import { Input } from "@/shared/ui/input";
import { Label } from "@/shared/ui/label";

import { forceSubmitAll, unblockAll, type Participant } from "../api";
import { answeredPercent, candidates, named, search, type BulkAction } from "../bulk";

const SEND = { unblock: unblockAll, force_submit: forceSubmitAll };
const SURE_ID = "bulk-sure";

const Row = memo(function Row({
  id,
  name,
  place,
  detail,
  checked,
  onToggle,
}: {
  id: string;
  name: string;
  place: string;
  detail: string;
  checked: boolean;
  onToggle: (id: string, on: boolean) => void;
}) {
  return (
    <li className="border-b border-border last:border-0">
      <label className="flex items-center gap-3 px-3 py-2">
        <Checkbox checked={checked} onCheckedChange={(on) => onToggle(id, on)} />
        <span className="min-w-0 flex-1">
          <span className="block font-medium break-words text-foreground">{name}</span>
          <span className="block text-xs text-muted-foreground">{place}</span>
        </span>
        <span className="shrink-0 text-xs whitespace-nowrap text-muted-foreground tabular-nums">
          {detail}
        </span>
      </label>
    </li>
  );
});

export default function BulkDialog({
  exam,
  action,
  participants,
  strikeLimit,
  onClose,
  onChanged,
}: {
  exam: string;
  action: BulkAction;
  /** Seluruh peserta ujian, mengikuti event. */
  participants: readonly Participant[];
  strikeLimit: number;
  onClose: () => void;
  /** Ada yang mungkin sudah ditindak, juga bila permintaannya gagal di tengah. */
  onChanged: () => void;
}) {
  const { t } = useTranslation();
  const rows = candidates(action, participants);
  const [query, setQuery] = useState("");
  const shown = search(rows, query);
  // Buka Blokir menawarkan semuanya; Paksa Kumpul dipilih satu per satu karena tidak bisa dibatalkan.
  const { selected, setMany } = useSelection(
    action === "unblock" ? rows.map((row) => row.participant_id) : [],
  );
  const chosen = rows.filter((row) => selected.has(row.participant_id));
  const [sure, setSure] = useState(false);

  const send = useBatches((batch) => SEND[action](exam, batch.ids, batch.key), onChanged);
  const processed = send.results?.flatMap((result) => result.processed) ?? [];
  const skipped = send.results?.flatMap((result) => result.skipped) ?? [];

  // Pilihan yang berubah harus diyakini lagi.
  const choose = useCallback(
    (ids: readonly string[], on: boolean) => {
      setSure(false);
      setMany(ids, on);
    },
    [setMany],
  );
  const toggle = useCallback((id: string, on: boolean) => choose([id], on), [choose]);

  const title = t(`monitoring.bulk.${action}.title`);
  const body = send.results ? (
    <BulkResultView
      title={title}
      summary={[
        t(`monitoring.bulk.${action}.done`, { total: processed.length }),
        skipped.length > 0 ? t("monitoring.bulk.skipped", { total: skipped.length }) : "",
      ]
        .join(" ")
        .trim()}
      skipped={named(skipped, participants, (reason) => t(`monitoring.bulk.reason.${reason}`))}
      onClose={onClose}
    />
  ) : !send.started ? (
    <>
      <DialogHeader>
        <DialogTitle className="pr-6">{title}</DialogTitle>
        <DialogDescription>{t(`monitoring.bulk.${action}.description`)}</DialogDescription>
      </DialogHeader>
      <Input
        type="search"
        maxLength={100}
        aria-label={t("monitoring.bulk.search")}
        placeholder={t("monitoring.bulk.search")}
        value={query}
        onChange={(event) => setQuery(event.target.value)}
      />
      <div className="flex flex-wrap items-center justify-between gap-2">
        <SelectAllButton
          visibleIds={shown.map((row) => row.participant_id)}
          selected={selected}
          onChange={choose}
        />
        <span className="text-sm text-muted-foreground" aria-live="polite">
          {t("monitoring.bulk.selected", { selected: chosen.length, total: rows.length })}
        </span>
      </div>
      {shown.length === 0 ? (
        <p className="rounded-md border border-dashed border-border py-6 text-center text-sm text-muted-foreground">
          {t(rows.length === 0 ? `monitoring.bulk.${action}.empty` : "monitoring.bulk.no_match")}
        </p>
      ) : (
        <ul
          aria-label={t("monitoring.bulk.list")}
          className="max-h-60 overflow-y-auto rounded-md border border-border text-sm"
        >
          {shown.map((row) => (
            <Row
              key={row.participant_id}
              id={row.participant_id}
              name={row.name}
              place={[row.class_name, row.room_name].filter(Boolean).join(" · ")}
              detail={
                action === "unblock"
                  ? t("monitoring.strikes", { strikes: row.strikes, limit: strikeLimit })
                  : t("monitoring.bulk.answered", { percent: answeredPercent(row) })
              }
              checked={selected.has(row.participant_id)}
              onToggle={toggle}
            />
          ))}
        </ul>
      )}
      <div className="flex items-center gap-2">
        <Checkbox
          id={SURE_ID}
          checked={sure && chosen.length > 0}
          disabled={chosen.length === 0}
          onCheckedChange={(on) => setSure(on)}
        />
        <Label htmlFor={SURE_ID}>
          {t(`monitoring.bulk.${action}.check`, { total: chosen.length })}
        </Label>
      </div>
      <DialogFooter>
        <Button variant="outline" onClick={onClose}>
          {t("common.actions.cancel")}
        </Button>
        <Button
          variant={action === "force_submit" ? "destructive" : "default"}
          disabled={!sure || chosen.length === 0}
          onClick={() => send.start(chosen.map((row) => row.participant_id))}
        >
          {t(`monitoring.actions.${action}`)}
        </Button>
      </DialogFooter>
    </>
  ) : (
    <BatchProgressView
      title={title}
      progress={send.progress}
      pending={send.pending}
      interrupted={t("monitoring.bulk.interrupted", send.progress)}
      error={send.error}
      onRetry={send.resume}
      onClose={onClose}
    />
  );

  return (
    <Dialog open onOpenChange={(next) => !next && !send.pending && onClose()}>
      <DialogContent role="alertdialog" className="sm:max-w-lg">
        {body}
      </DialogContent>
    </Dialog>
  );
}
