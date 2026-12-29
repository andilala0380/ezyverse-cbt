// Gambar untuk disematkan di dokumen Word: PNG, JPEG, dan GIF apa adanya, WebP diubah ke PNG lewat
// kanvas (PRD QB-10).
import type { DocxImage } from "./content";

const DIRECT: Record<string, DocxImage["type"]> = {
  "image/png": "png",
  "image/jpeg": "jpg",
  "image/gif": "gif",
};

export async function loadImage(url: string, signal: AbortSignal): Promise<DocxImage | null> {
  const response = await fetch(url, { signal });
  if (!response.ok) return null;
  const blob = await response.blob();
  const bitmap = await createImageBitmap(blob);
  try {
    const { width, height } = bitmap;
    const type = DIRECT[blob.type];
    if (type) return { data: await blob.arrayBuffer(), type, width, height };
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    canvas.getContext("2d")?.drawImage(bitmap, 0, 0);
    const png = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
    return png && { data: await png.arrayBuffer(), type: "png", width, height };
  } finally {
    bitmap.close();
  }
}
