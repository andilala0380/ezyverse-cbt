/** Alamat halaman bank soal. */
export const BANK_PATH = "/admin/question-packages";
export const packagePath = (id: string) => `${BANK_PATH}/${id}`;
export const newQuestionPath = (id: string) => `${packagePath(id)}/questions/new`;
export const questionPath = (id: string, questionId: string) =>
  `${packagePath(id)}/questions/${questionId}`;
