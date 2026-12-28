// Paket soal → dokumen Word dalam format blok `[SOAL]` milik templat import (PRD QB-10; FE §18),
// diporting dari `docxQuestionExporter.ts` v1.6. Isi yang mirip penanda diberi `LITERAL` agar
// import mengembalikan tipe, kunci, dan jumlah soal yang sama (Q-156 opsi a).
import {
  AlignmentType,
  BorderStyle,
  Document,
  Paragraph,
  type ParagraphChild,
  TextRun,
} from "docx";

import type { Passage, Question } from "../api";
import {
  letter,
  LITERAL,
  needsLiteral,
  needsLiteralOption,
  pairSeparator,
  type QuestionKind,
} from "../docx-import/rules";
import { type Images, type Line, linesOf, runsOf, singleLine } from "./content";

export interface PackageInfo {
  code: string;
  name: string;
  subject?: string;
  examType?: string;
  grade: number;
}

export interface ExportSource {
  info: PackageInfo;
  questions: readonly Question[];
  passages: readonly Passage[];
  images: Images;
  /** Alamat halaman soal di aplikasi, tujuan tautan audio dan video. */
  linkOf: (question: Question) => string;
  exportedAt: Date;
}

/** Tulisan *Tipe Soal*; bagian dari format berkas, jadi tidak diterjemahkan. */
const TYPE_LABELS: Record<QuestionKind, string> = {
  multiple_choice: "Pilihan Ganda",
  complex_multiple_choice: "Pilihan Ganda Kompleks",
  true_false: "Benar/Salah",
  multiple_true_false: "Benar/Salah Majemuk",
  matching: "Menjodohkan",
  essay: "Uraian",
};

const FONT = "Calibri";
const ACCENT = "1E40AF";
const MUTED = "64748B";
/** 2 cm dalam satuan twip; gambar 600 piksel muat di antara margin A4. */
const MARGIN = 1134;
const WIDE = 600;
const NARROW = 300;

const field = (label: string, value?: string) =>
  new Paragraph({
    spacing: { before: 40, after: 40 },
    children: [
      new TextRun({ text: value === undefined ? `${label}:` : `${label}: `, bold: true }),
      ...(value === undefined ? [] : [new TextRun(value)]),
    ],
  });
const paragraph = (children: ParagraphChild[]) =>
  new Paragraph({ spacing: { before: 20, after: 40 }, children });

function questionBlock(
  question: Question,
  position: number,
  passage: Passage | undefined,
  { images, linkOf }: ExportSource,
): Paragraph[] {
  const kind = question.type as QuestionKind;
  const link = linkOf(question);
  const runs = (line: Line, maxWidth = WIDE) => runsOf(line, { images, link, maxWidth });
  const marked = (line: Line, maxWidth = WIDE) => [
    ...(needsLiteral(line.text) ? [new TextRun(LITERAL)] : []),
    ...runs(line, maxWidth),
  ];
  const content = (markdown: string) => linesOf(markdown).map((line) => paragraph(marked(line)));
  /** `A. teks`; baris berikutnya menjadi paragraf lanjutan opsi yang sama. */
  const item = (index: number, markdown: string, literal = false, suffix = ""): Paragraph[] => {
    const lines = linesOf(markdown);
    const [first = { text: "", tokens: [] }, ...rest] = lines;
    // Import hanya mengenali label K ke atas bila isinya bertanda.
    const mark = literal || index > 9 || needsLiteralOption(first.text);
    const rows = [
      [new TextRun(`${letter(index)}. ${mark ? LITERAL : ""}`), ...runs(first, NARROW)],
      ...rest.map((line) => [new TextRun(LITERAL), ...runs(line, NARROW)]),
    ];
    if (suffix) rows.at(-1)?.push(new TextRun({ text: suffix, bold: true, color: ACCENT }));
    return rows.map(paragraph);
  };
  const keys = (options: Question["options"]) =>
    options.flatMap(({ is_correct }, at) => (is_correct ? [letter(at)] : [])).join(", ") || "-";

  const type = field("Tipe Soal", TYPE_LABELS[kind]);
  const weight = question.weight === 1 ? [] : [field("Bobot", String(question.weight))];
  const out: Paragraph[] = [
    new Paragraph({
      spacing: { before: 240, after: 80 },
      keepNext: true,
      children: [new TextRun({ text: `[SOAL ${position}]`, bold: true, size: 24, color: ACCENT })],
    }),
    // Seperti v1.6: tipe menjodohkan ditulis setelah pasangannya, karena import membaca baris ber-`=`
    // sebagai pasangan begitu tipenya diketahui.
    ...(kind === "matching" ? [] : [type]),
    ...weight,
  ];
  if (passage) {
    const title = singleLine(passage.title);
    const mark = needsLiteral(title.text) ? LITERAL : "";
    out.push(
      field("Stimulus"),
      paragraph([new TextRun({ text: mark + title.text, bold: true })]),
      ...content(passage.content),
    );
  }
  out.push(field("Pertanyaan"), ...content(question.content));

  switch (kind) {
    case "multiple_choice":
    case "complex_multiple_choice":
      out.push(
        field("Pilihan Jawaban"),
        ...question.options.flatMap((option, at) => item(at, option.content)),
        field("Kunci Jawaban", keys(question.options)),
      );
      break;
    case "true_false": {
      const texts = question.options.map((option) => option.content.trim().toLowerCase());
      if (texts[0] === "benar" && texts[1] === "salah") {
        const correct = question.options.find((option) => option.is_correct);
        out.push(field("Kunci Jawaban", correct?.content.trim() ?? "-"));
      } else {
        out.push(
          field("Pilihan Jawaban"),
          ...question.options.flatMap((option, at) => item(at, option.content, true)),
          field("Kunci Jawaban", keys(question.options)),
        );
      }
      break;
    }
    case "multiple_true_false":
      out.push(
        field("Pernyataan"),
        ...question.statements.flatMap(({ content: text, is_true }, at) =>
          item(at, text, false, ` = ${is_true ? "B" : "S"}`),
        ),
      );
      break;
    case "matching":
      out.push(field("Pasangan"));
      for (const { left_content, right_content } of question.pairs) {
        const [left, right] = [singleLine(left_content), singleLine(right_content)];
        const joined = `${left.text} = ${right.text}`;
        const plain = pairSeparator(joined) === left.text.length + 1;
        out.push(
          paragraph([
            ...(needsLiteral(joined) ? [new TextRun(LITERAL)] : []),
            ...runs(left, NARROW),
            new TextRun(plain ? " = " : ` ${LITERAL}= `),
            ...runs(right, NARROW),
          ]),
        );
      }
      out.push(type);
      break;
    case "essay":
      break;
  }
  if (question.explanation?.trim()) {
    out.push(field("Pembahasan"), ...content(question.explanation));
  }
  out.push(
    new Paragraph({
      spacing: { before: 120, after: 120 },
      border: { bottom: { style: BorderStyle.SINGLE, size: 6, color: "CBD5E1", space: 1 } },
    }),
  );
  return out;
}

function headerBlock({ info, questions, exportedAt }: ExportSource): Paragraph[] {
  const line = (label: string, value: string | undefined) =>
    value
      ? [
          new Paragraph({
            spacing: { after: 20 },
            children: [
              new TextRun({ text: `${label}: `, color: MUTED }),
              new TextRun({ text: singleLine(value).text, bold: true }),
            ],
          }),
        ]
      : [];
  return [
    new Paragraph({
      alignment: AlignmentType.CENTER,
      spacing: { after: 160 },
      children: [
        new TextRun({ text: `BANK SOAL ${info.code}`, bold: true, size: 32, color: ACCENT }),
      ],
    }),
    ...line("Nama Paket", info.name),
    ...line("Mata Pelajaran", info.subject),
    ...line("Ujian", info.examType),
    ...line("Kelas", String(info.grade)),
    ...line("Jumlah Soal", String(questions.length)),
    ...line(
      "Diekspor",
      exportedAt.toLocaleString("id-ID", { dateStyle: "long", timeStyle: "short" }),
    ),
    // "Petunjuk" membuat import mengenali bagian ini sebagai pembuka, bukan soal yang tidak terbaca.
    new Paragraph({
      spacing: { before: 120, after: 120 },
      children: [
        new TextRun({
          text: "Petunjuk: berkas ini dapat diimpor kembali lewat Import soal. Jangan ubah tulisan [SOAL], Tipe Soal, Bobot, Kunci Jawaban, dan label lainnya.",
          italics: true,
          size: 18,
          color: MUTED,
        }),
      ],
    }),
  ];
}

export function buildDocument(source: ExportSource): Document {
  const passages = new Map(source.passages.map((passage) => [passage.id, passage]));
  return new Document({
    title: `Bank Soal ${source.info.code}`,
    creator: "Ezyverse CBT",
    styles: { default: { document: { run: { font: FONT, size: 22 } } } },
    sections: [
      {
        properties: {
          page: { margin: { top: MARGIN, right: MARGIN, bottom: MARGIN, left: MARGIN } },
        },
        children: [
          ...headerBlock(source),
          ...source.questions.flatMap((question, at) =>
            questionBlock(question, at + 1, passages.get(question.passage_id ?? ""), source),
          ),
        ],
      },
    ],
  });
}
