// Bagian-bagian soal yang sudah dikenali → body soal API, beserta masalah yang harus diperbaiki guru.
// Berbeda dari v1.6, kunci tidak pernah ditebak (PRD QB-07; Q-155 opsi a).
import type { components } from "@/shared/types/api";

import type { ImageRef, Rich } from "./rich";
import {
  keyLetters,
  letter,
  LITERAL,
  pairSeparator,
  type QuestionKind,
  statementOf,
  truth,
} from "./rules";

export type QuestionRequest = components["schemas"]["QuestionRequest"];

export type ProblemCode =
  | "missing_key"
  | "invalid_key"
  | "many_keys"
  | "empty_option"
  | "invalid_pair"
  | "equation"
  | "symbol"
  | "unsupported_image";

export interface ParsedQuestion {
  question: QuestionRequest;
  /** Awal teks soal, agar guru menemukannya di berkas. */
  snippet: string;
  problems: ProblemCode[];
  images: ImageRef[];
}

/** `label` = huruf yang ditulis di dokumen; `null` bila opsinya tidak berlabel. */
export interface OptionParts {
  label: string | null;
  content: Rich[];
  /** Isinya bertanda `LITERAL`, sehingga opsi Benar/Salah memakai teksnya apa adanya. */
  literal?: boolean;
}

export interface QuestionParts {
  kind: QuestionKind;
  stem: Rich[];
  options: OptionParts[];
  pairs: Rich[];
  notes: Rich[];
  key: Rich;
  weight?: number;
}

const SNIPPET = 60;
export function snippetOf(text: string): string {
  const line = text.replace(/\s+/g, " ").trim();
  return line.length > SNIPPET ? `${line.slice(0, SNIPPET).trimEnd()}…` : line;
}

const paragraphs = (parts: readonly Rich[], emphasis = true) =>
  parts
    .map((part) => part.markdown({ emphasis }))
    .filter(Boolean)
    .join("\n\n");
/** Tebal dan miring di opsi dibuang seperti v1.6: guru sering menebalkan jawaban yang benar. */
const optionText = (parts: readonly Rich[]) => paragraphs(parts, false);

/** Kunci Benar/Salah: huruf opsi yang ditulis, lalu kata, lalu `B`/`S` (dan `A` = Benar, v1.6). */
function trueFalseKey(key: string, options: readonly OptionParts[]): boolean | null {
  const typed = options.length === 2 ? options : [];
  const letters = keyLetters(key);
  if (typed.length && typed.every(({ literal }) => literal)) {
    return letters.length === 1 && /^[AB]$/.test(letters[0] ?? "") ? letters[0] === "A" : null;
  }
  const chosen =
    letters.length === 1
      ? typed.findIndex(({ label }, at) => (label ?? letter(at)) === letters[0])
      : -1;
  if (chosen >= 0) {
    const text = optionText(typed[chosen]?.content ?? []);
    if (/benar|true/i.test(text)) return true;
    if (/salah|false/i.test(text)) return false;
    return chosen === 0;
  }
  if (/\b(?:tidak|bukan)\s/i.test(key)) return null;
  const [yes, no] = [/benar|true/i.test(key), /salah|false/i.test(key)];
  if (yes !== no) return yes;
  return key.trim().toUpperCase() === "A" ? true : truth(key);
}

export function buildQuestion(parts: QuestionParts): ParsedQuestion {
  const { kind, options, pairs, notes } = parts;
  const problems = new Set<ProblemCode>();
  const key = parts.key.text.trim() === "-" ? "" : parts.key.text.trim();
  const used: Rich[] = [...parts.stem, ...notes];
  const question: QuestionRequest = { type: kind, content: paragraphs(parts.stem) };
  const explanation = paragraphs(notes);
  if (explanation) question.explanation = explanation;
  if (parts.weight !== undefined) question.weight = parts.weight;

  switch (kind) {
    case "multiple_choice":
    case "complex_multiple_choice": {
      const letters = keyLetters(key);
      const labels = options.map(({ label }, at) => label ?? letter(at));
      question.options = options.map(({ content }, at) => ({
        content: optionText(content),
        is_correct: letters.includes(labels[at] ?? ""),
      }));
      const correct = question.options.filter((option) => option.is_correct).length;
      if (!key) problems.add("missing_key");
      else if (!correct || letters.some((item) => !labels.includes(item))) {
        problems.add("invalid_key");
      } else if (kind === "multiple_choice" && correct > 1) problems.add("many_keys");
      if (question.options.some((option) => !option.content)) problems.add("empty_option");
      used.push(...options.flatMap(({ content }) => content));
      break;
    }
    case "true_false": {
      const correct = trueFalseKey(key, options);
      if (correct === null) problems.add(key ? "invalid_key" : "missing_key");
      const texts = options.map(({ content }) => optionText(content));
      const own =
        texts.length === 2 &&
        texts.every(Boolean) &&
        (options.every(({ literal }) => literal) ||
          !texts.some((text) => /benar|salah|true|false/i.test(text)));
      question.options = (own ? texts : ["Benar", "Salah"]).map((content, at) => ({
        content,
        is_correct: correct !== null && correct === (at === 0),
      }));
      if (own) used.push(...options.flatMap(({ content }) => content));
      break;
    }
    case "multiple_true_false": {
      const keys = key.split(/[,;\s]+/).map(truth);
      question.statements = options.map(({ label, content }, at) => {
        const last = statementOf(content.at(-1) ?? parts.key, label !== null);
        const correct = last.correct ?? keys[at] ?? null;
        if (correct === null) problems.add(key ? "invalid_key" : "missing_key");
        const body = [...content.slice(0, -1), last.content];
        used.push(...body);
        return { content: optionText(body), is_true: correct };
      });
      if (question.statements.some((item) => !item.content)) problems.add("empty_option");
      break;
    }
    case "matching": {
      question.pairs = pairs.flatMap((line) => {
        used.push(line);
        const at = pairSeparator(line.text);
        const mark = line.text[at - 1] === LITERAL ? 1 : 0;
        const left = line.slice(0, Math.max(at - mark, 0)).markdown({ emphasis: false });
        const right = line.slice(at + 1).markdown({ emphasis: false });
        if (at >= 0 && left && right) return [{ left_content: left, right_content: right }];
        problems.add("invalid_pair");
        return [];
      });
      break;
    }
    case "essay":
      if (!explanation && key) {
        question.explanation = parts.key.markdown();
        used.push(parts.key);
      }
      break;
  }

  for (const unreadable of used.flatMap((part) => part.unreadable)) problems.add(unreadable);
  const images = used.flatMap((part) => part.images);
  if (images.some((image) => image.path === null)) problems.add("unsupported_image");
  return {
    question,
    snippet: snippetOf(parts.stem.map((part) => part.text).join(" ")),
    problems: [...problems],
    images,
  };
}
