// Renderer Markdown + KaTeX (FE §2, ADR-0015), diporting dari v1.6. Berat (±130 KB gzip), jadi hanya
// dimuat lewat `MarkdownRenderer` di `shared/ui`. HTML mentah tampil sebagai teks, dan tabel Markdown
// tidak didukung, sama seperti v1.6.
import "katex/dist/katex.min.css";

import Markdown, { type Components, defaultUrlTransform } from "react-markdown";
import rehypeKatex from "rehype-katex";
import remarkMath from "remark-math";

import { isMediaRef, mediaTagsToMarkdown, type MediaUrls } from "./media";
import { MediaUrlsContext, MediaView } from "./media-view";

const components: Components = {
  img: ({ src, alt }) => <MediaView src={typeof src === "string" ? src : undefined} alt={alt} />,
  // Alamat yang ditolak (`javascript:` dan sejenisnya) menjadi kosong; teksnya tetap tampil.
  a: ({ href, children }) =>
    href ? (
      <a href={href} target="_blank" rel="noopener noreferrer">
        {children}
      </a>
    ) : (
      <>{children}</>
    ),
};

interface HtmlNode {
  properties?: Record<string, unknown>;
  children?: HtmlNode[];
}

/** Rumus blok digulir di kotaknya sendiri, jadi harus dapat dicapai dengan keyboard (FE §15). */
function rehypeFocusableMath() {
  const visit = (node: HtmlNode) => {
    const classes = node.properties?.className;
    if (Array.isArray(classes) && classes.includes("katex-display")) {
      node.properties = { ...node.properties, tabIndex: 0 };
      return;
    }
    node.children?.forEach(visit);
  };
  return visit;
}

/** `media:` hanya lolos untuk gambar; [`MediaView`] yang menentukan boleh dimuat atau tidak. */
const urlTransform = (url: string, key: string) =>
  key === "src" && isMediaRef(url) ? url : defaultUrlTransform(url);

export default function MarkdownContent({
  children,
  media,
}: {
  children: string;
  media: MediaUrls;
}) {
  return (
    <MediaUrlsContext value={media}>
      <Markdown
        remarkPlugins={[remarkMath]}
        rehypePlugins={[rehypeKatex, rehypeFocusableMath]}
        components={components}
        urlTransform={urlTransform}
      >
        {mediaTagsToMarkdown(children)}
      </Markdown>
    </MediaUrlsContext>
  );
}
