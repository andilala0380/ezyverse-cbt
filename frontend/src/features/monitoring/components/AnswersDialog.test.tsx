import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import { i18n } from "@/shared/i18n";
import { ApiError } from "@/shared/lib/api-client";

import type { ParticipantAnswers, ReviewedQuestion } from "../api";
import AnswersDialog from "./AnswersDialog";

const api = vi.hoisted(() => ({ getAnswers: vi.fn() }));
vi.mock("../api", () => api);

const part = (id: string, content: string) => ({ id, content });

function question(over: Partial<ReviewedQuestion> & { type: string }): ReviewedQuestion {
  return {
    id: over.type,
    number: 1,
    content: `Soal ${over.type}`,
    options: [],
    statements: [],
    matching: null,
    passage_id: null,
    version: 1,
    answer: null,
    doubtful: false,
    result: null,
    points: null,
    weight: 1,
    key: null,
    ...over,
  };
}

const OPTIONS = [part("o1", "Satu"), part("o2", "Dua"), part("o3", "Tiga")];

/** Enam tipe soal, dengan setiap hasil penilaian. */
const QUESTIONS: ReviewedQuestion[] = [
  question({
    type: "multiple_choice",
    number: 1,
    options: OPTIONS,
    passage_id: "w1",
    answer: "o2",
    key: ["o2"],
    result: "correct",
    points: 1,
    doubtful: true,
  }),
  question({
    type: "complex_multiple_choice",
    number: 2,
    options: OPTIONS,
    passage_id: "w1",
    answer: ["o1", "o2"],
    key: ["o1", "o3"],
    result: "partial",
    points: 2 / 3,
    weight: 2,
  }),
  question({ type: "true_false", number: 3, options: OPTIONS.slice(0, 2), key: ["o1"] }),
  question({
    type: "multiple_true_false",
    number: 4,
    statements: [part("s1", "Pernyataan satu"), part("s2", "Pernyataan dua")],
    answer: { s1: false },
    key: { s1: true, s2: false },
    result: "wrong",
    points: 0,
  }),
  question({
    type: "matching",
    number: 5,
    // Huruf mengikuti urutan `right` milik peserta, bukan urutan kuncinya.
    matching: {
      left: [part("l1", "Jakarta"), part("l2", "Bandung")],
      right: [
        { index: 0, content: "Jawa Barat" },
        { index: 1, content: "DKI" },
      ],
    },
    answer: { l1: 1, l2: 1 },
    key: { l1: 1, l2: 0 },
    result: "partial",
    points: 0.5,
  }),
  question({
    type: "essay",
    number: 6,
    answer: "Baris satu\n**bukan tebal**",
    result: "ungraded",
  }),
];

function response(over: Partial<ParticipantAnswers> = {}): ParticipantAnswers {
  return {
    keys_visible: true,
    questions: QUESTIONS,
    passages: [{ id: "w1", title: "Wacana kota", content: "Isi wacana" }],
    media: {},
    ...over,
  };
}

const BUDI = { exam: "e1", participantId: "p1", name: "Budi", place: "X-2" };

function setup() {
  const onClosed = vi.fn();
  render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <I18nextProvider i18n={i18n}>
        <AnswersDialog {...BUDI} onClosed={onClosed} />
      </I18nextProvider>
    </QueryClientProvider>,
  );
  return { onClosed };
}

const article = (number: number) => screen.findByRole("article", { name: `Soal ${number}` });
/** Teks setiap baris jawaban sebuah soal. */
async function rows(number: number): Promise<(string | null)[]> {
  const found = await article(number);
  // Setiap potongan Markdown muncul sendiri-sendiri setelah penampilnya selesai dimuat.
  await waitFor(() => {
    for (const content of found.querySelectorAll('[data-slot="markdown"]')) {
      expect(content.querySelector("p")).toBeTruthy();
    }
  });
  return within(found)
    .queryAllByRole("listitem")
    .map((item) => item.textContent);
}

// Memuat penampil Markdown pertama kali dapat lebih lama dari batas `waitFor`.
beforeAll(async () => {
  await import("@/shared/lib/markdown/markdown-content");
}, 30_000);
afterEach(() => vi.clearAllMocks());

describe("AnswersDialog (PRD PRC-02, ADR-0027)", () => {
  it("enam tipe soal dengan jawaban, hasil, skor, dan kunci", async () => {
    api.getAnswers.mockResolvedValue(response());
    setup();
    expect(await screen.findByRole("dialog", { name: "Jawaban Budi" })).toBeTruthy();
    expect(await rows(1)).toEqual(["A.Satu", "B.DuaJawaban siswaKunci", "C.Tiga"]);
    expect(await rows(2)).toEqual([
      "A.SatuJawaban siswaKunci",
      "B.DuaJawaban siswa",
      "C.TigaKunci",
    ]);
    expect(await rows(3)).toEqual(["A.SatuKunci", "B.Dua"]);
    expect(await rows(4)).toEqual([
      "Pernyataan satuJawaban siswa:SalahKunci:Benar",
      "Pernyataan duaJawaban siswa:–Kunci:Salah",
    ]);
    expect(await rows(5)).toEqual([
      "A.Jawa Barat",
      "B.DKI",
      "JakartaJawaban siswa:BKunci:B",
      "BandungJawaban siswa:BKunci:A",
    ]);
    // Uraian tampil sebagai teks yang diketik siswa, bukan Markdown.
    expect((await article(6)).textContent).toContain("Baris satu\n**bukan tebal**");

    const first = within(await article(1));
    expect(first.getByText("Benar")).toBeTruthy();
    expect(first.getByText("Ragu-ragu")).toBeTruthy();
    expect(within(await article(2)).getByText(/Skor 0,67 dari 2$/)).toBeTruthy();
    expect(within(await article(3)).getByText("Belum dijawab")).toBeTruthy();
    expect(within(await article(3)).queryByText(/Skor/)).toBeNull();
    expect(within(await article(4)).getByText(/Skor 0 dari 1$/)).toBeTruthy();
    for (const total of [
      "Benar: 1",
      "Benar sebagian: 2",
      "Salah: 1",
      "Perlu dinilai: 1",
      "Belum dijawab: 1",
    ]) {
      expect(screen.getByText(total)).toBeTruthy();
    }
    // Wacana bersama hanya terbuka di soal pertamanya.
    const passages = screen.getAllByText("Wacana kota").map((title) => title.closest("details"));
    expect(passages.map((passage) => passage?.open)).toEqual([true, false]);
  });

  it("tanpa kunci dari server tidak ada penanda kunci di mana pun", async () => {
    api.getAnswers.mockResolvedValue(
      response({
        keys_visible: false,
        questions: QUESTIONS.map((item) => ({ ...item, key: null })),
      }),
    );
    setup();
    expect(await rows(5)).toContain("JakartaJawaban siswa:B");
    expect(screen.getByRole("dialog").textContent).not.toContain("Kunci");
  });

  it("dimuat ulang hanya lewat tombol, dan menampilkan jawaban terbaru", async () => {
    const only = question({ type: "essay", answer: "lama", result: "ungraded" });
    api.getAnswers.mockResolvedValueOnce(response({ questions: [only] }));
    setup();
    expect(await screen.findByText("lama")).toBeTruthy();
    fireEvent(window, new Event("focus"));
    expect(api.getAnswers).toHaveBeenCalledTimes(1);
    api.getAnswers.mockResolvedValueOnce(response({ questions: [{ ...only, answer: "baru" }] }));
    fireEvent.click(screen.getByRole("button", { name: "Muat ulang" }));
    expect(await screen.findByText("baru")).toBeTruthy();
    expect(api.getAnswers).toHaveBeenLastCalledWith("e1", "p1");
  });

  it("galat tampil dan dapat dicoba lagi; tanpa soal ada keterangan; ditutup sekali", async () => {
    api.getAnswers.mockRejectedValueOnce(
      new ApiError(403, { code: "forbidden", message: "Akses ditolak.", details: {} } as never),
    );
    const { onClosed } = setup();
    expect((await screen.findByRole("alert")).textContent).toBe("Akses ditolak.");
    api.getAnswers.mockResolvedValueOnce(response({ questions: [], passages: [] }));
    fireEvent.click(screen.getByRole("button", { name: "Muat ulang" }));
    expect(await screen.findByText("Tidak ada soal yang dapat ditampilkan.")).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Tutup" }));
    await waitFor(() => expect(onClosed).toHaveBeenCalledOnce());
  });
});
