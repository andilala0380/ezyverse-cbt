// Dialog rumus LaTeX (PRD QB-04): templat dari v1.6 dan pratinjau langsung.
import { type RefObject, useDeferredValue, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/shared/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";
import { FormField } from "@/shared/ui/form-field";
import { MarkdownRenderer } from "@/shared/ui/markdown-renderer";
import { OptionSelect } from "@/shared/ui/option-select";
import { Textarea } from "@/shared/ui/textarea";

import { formulaMarkdown, insertText } from "./markdown-edits";

/** Nama templat → LaTeX yang disisipkan dan lambang di tombolnya. */
const TEMPLATES = {
  fraction: ["\\frac{a}{b}", "a⁄b"],
  root: ["\\sqrt{x}", "√x"],
  nth_root: ["\\sqrt[n]{x}", "ⁿ√x"],
  power: ["x^{n}", "xⁿ"],
  subscript: ["x_{n}", "xₙ"],
  sum: ["\\sum_{i=1}^{n}", "Σ"],
  integral: ["\\int_{a}^{b}", "∫"],
  limit: ["\\lim_{x \\to \\infty}", "lim"],
  absolute: ["\\left|x\\right|", "|x|"],
  pi: ["\\pi", "π"],
  infinity: ["\\infty", "∞"],
  less_equal: ["\\leq", "≤"],
  greater_equal: ["\\geq", "≥"],
  not_equal: ["\\neq", "≠"],
  times: ["\\times", "×"],
  divide: ["\\div", "÷"],
  degree: ["^{\\circ}", "°"],
} as const;
const INLINE = "inline";
const BLOCK = "block";
const TEMPLATE_KEYS = Object.keys(TEMPLATES) as (keyof typeof TEMPLATES)[];

export function FormulaDialog({
  returnFocus,
  onInsert,
  onClose,
}: {
  /** Kotak teks yang mendapat fokus kembali setelah dialog ditutup. */
  returnFocus: RefObject<HTMLElement | null>;
  /** Markdown rumus yang siap disisipkan. */
  onInsert: (markdown: string) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const input = useRef<HTMLTextAreaElement>(null);
  const [formula, setFormula] = useState("");
  const [layout, setLayout] = useState(INLINE);
  const preview = useDeferredValue(formula);
  const block = layout === BLOCK;

  const addTemplate = (latex: string) => {
    const element = input.current;
    if (!element) return;
    const next = insertText(
      { text: formula, start: element.selectionStart, end: element.selectionEnd },
      latex,
    );
    setFormula(next.text);
    requestAnimationFrame(() => {
      element.focus();
      element.setSelectionRange(next.start, next.end);
    });
  };

  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-xl" finalFocus={returnFocus}>
        <DialogHeader>
          <DialogTitle>{t("question_bank.formula.title")}</DialogTitle>
          <DialogDescription>{t("question_bank.formula.description")}</DialogDescription>
        </DialogHeader>
        <div
          role="group"
          aria-label={t("question_bank.formula.templates")}
          className="flex flex-wrap gap-1"
        >
          {TEMPLATE_KEYS.map((key) => {
            const [latex, symbol] = TEMPLATES[key];
            return (
              <Button key={key} variant="outline" size="sm" onClick={() => addTemplate(latex)}>
                <span aria-hidden="true">{symbol}</span>
                <span className="sr-only">{t(`question_bank.formula.template.${key}`)}</span>
              </Button>
            );
          })}
        </div>
        <FormField id="formula" label={t("question_bank.formula.input")}>
          <Textarea
            id="formula"
            ref={input}
            className="font-mono"
            spellCheck={false}
            value={formula}
            onChange={(event) => setFormula(event.target.value)}
          />
        </FormField>
        <FormField id="formula-layout" label={t("question_bank.formula.layout")}>
          <OptionSelect
            id="formula-layout"
            value={layout}
            onChange={setLayout}
            options={[
              { value: INLINE, label: t("question_bank.formula.inline") },
              { value: BLOCK, label: t("question_bank.formula.block") },
            ]}
          />
        </FormField>
        <div className="min-h-16 rounded-lg border border-border bg-muted/40 p-3">
          <p className="mb-1 text-xs text-muted-foreground">{t("question_bank.preview.title")}</p>
          {preview.trim() ? (
            <MarkdownRenderer>{formulaMarkdown(preview, block)}</MarkdownRenderer>
          ) : null}
        </div>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            {t("common.actions.cancel")}
          </Button>
          <Button
            disabled={!formula.trim()}
            onClick={() => onInsert(formulaMarkdown(formula, block))}
          >
            {t("question_bank.formula.insert")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
