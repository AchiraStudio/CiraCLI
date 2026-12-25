import { isValidElement, memo, ReactNode, useRef, useState } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import remarkMath from "remark-math";
import rehypeKatex from "rehype-katex";
import "katex/dist/katex.min.css";
import { normalizeMath } from "../math";
import { AnimatePresence } from "motion/react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, ChevronDown, ChevronUp, Copy, Image as ImageIcon, Maximize2 } from "lucide-react";
import type { Attachment } from "../api";
import { ImageLightbox, useImagePreview, useOpenPicture } from "./AttachmentStrip";

const COLLAPSE_THRESHOLD = 18;

export function CopyButton({ text, label }: { text: () => string; label: string }) {
  const [done, setDone] = useState(false);
  return (
    <button
      type="button"
      className="copy-btn"
      aria-label={label}
      onClick={() => {
        navigator.clipboard.writeText(text()).then(
          () => {
            setDone(true);
            setTimeout(() => setDone(false), 1500);
          },
          () => {},
        );
      }}
    >
      {done ? <Check size={13} aria-hidden="true" /> : <Copy size={13} aria-hidden="true" />}
      <span aria-live="polite">{done ? "Copied" : "Copy"}</span>
    </button>
  );
}

function extractCodeInfo(children: ReactNode): { lang: string; lines: number } {
  if (isValidElement<{ className?: string; children?: ReactNode }>(children)) {
    const cls = children.props.className ?? "";
    const match = /language-([^\s]+)/.exec(cls);
    const lang = match?.[1] ?? "code";
    const raw = typeof children.props.children === "string" ? children.props.children : "";
    const lines = raw ? raw.replace(/\n$/, "").split("\n").length : 0;
    return { lang, lines };
  }
  return { lang: "code", lines: 0 };
}

function CodeBlock({ children }: { children?: ReactNode }) {
  const ref = useRef<HTMLPreElement>(null);
  const { lang, lines } = extractCodeInfo(children);
  const collapsible = lines > COLLAPSE_THRESHOLD;
  const [expanded, setExpanded] = useState(!collapsible);

  return (
    <div className={collapsible && !expanded ? "code-block is-collapsed" : "code-block"}>
      <div className="code-block-head">
        <span className="code-lang">
          {lang}
          {lines > 0 && <span className="code-lines"> · {lines} lines</span>}
        </span>
        <div className="code-block-actions">
          {collapsible && (
            <button
              type="button"
              className="copy-btn"
              onClick={() => setExpanded((v) => !v)}
              aria-expanded={expanded}
            >
              {expanded ? <ChevronUp size={13} aria-hidden="true" /> : <ChevronDown size={13} aria-hidden="true" />}
              <span>{expanded ? "Collapse" : "Expand"}</span>
            </button>
          )}
          <CopyButton label="Copy code" text={() => ref.current?.textContent ?? ""} />
        </div>
      </div>
      <pre ref={ref} tabIndex={0}>
        {children}
      </pre>
      {collapsible && !expanded && (
        <button type="button" className="code-expand-bar" onClick={() => setExpanded(true)}>
          <ChevronDown size={13} aria-hidden="true" />
          <span>Show all {lines} lines</span>
        </button>
      )}
    </div>
  );
}

function InlineImage({
  alt,
  src,
  attachments,
  onOpen,
}: {
  alt?: string;
  src?: string;
  attachments?: Attachment[];
  onOpen: (info: { name: string; path?: string; size?: number }, dataUrl: string) => void;
}) {
  const cleanSrc = (src ?? "").trim().replace(/^file:\/\/\//i, "");
  const baseName = cleanSrc.split(/[\\/]/).pop()?.toLowerCase() ?? "";
  const matched = attachments?.find(
    (a) =>
      a.kind === "image" &&
      (a.path.toLowerCase() === cleanSrc.toLowerCase() || a.name.toLowerCase() === baseName),
  );
  const preview = useImagePreview(matched?.path ?? null, !!matched);
  const resolved = cleanSrc.startsWith("data:image/") ? cleanSrc : preview;
  const label = alt || matched?.name || baseName || "image";

  if (resolved) {
    return (
      <span className="md-img-wrap" data-ctx-file={matched?.path}>
        <button
          type="button"
          className="md-img-btn"
          onClick={() => onOpen({ name: label, path: matched?.path, size: matched?.size }, resolved)}
          title={`View ${label}`}
        >
          <img src={resolved} alt={label} draggable={false} />
          <span className="media-card-zoom" aria-hidden="true">
            <Maximize2 size={13} />
          </span>
        </button>
      </span>
    );
  }

  return (
    <span className="md-image">
      <ImageIcon size={12} aria-hidden="true" />
      <span>{label}</span>
    </span>
  );
}

/** Agent replies. Raw HTML is ignored, links open outside the app, local attachments render inline. */
export default memo(function Markdown({
  text,
  attachments,
}: {
  text: string;
  attachments?: Attachment[];
}) {
  const [lightbox, setLightbox] = useState<{
    att: { name: string; path?: string; size?: number };
    src: string;
  } | null>(null);
  // Inside a reply the picture opens in that reply's gallery.
  const openInGallery = useOpenPicture();

  return (
    <div className="md">
      <ReactMarkdown
        remarkPlugins={[remarkGfm, remarkMath]}
        rehypePlugins={[rehypeKatex]}
        components={{
          pre: ({ children }) => <CodeBlock>{children}</CodeBlock>,
          // Its own box, so a wide table can use more than the text column.
          table: ({ children }) => (
            <div className="table-wrap">
              <table>{children}</table>
            </div>
          ),
          a: ({ href, children }) => (
            <a
              href={href}
              onClick={(e) => {
                e.preventDefault();
                if (href && /^https?:/i.test(href)) openUrl(href).catch(() => {});
              }}
              onAuxClick={(e) => e.preventDefault()}
              title={href}
            >
              {children}
            </a>
          ),
          img: ({ alt, src }) => (
            <InlineImage
              alt={alt}
              src={src}
              attachments={attachments}
              onOpen={(att, dataUrl) =>
                openInGallery ? openInGallery(att, dataUrl) : setLightbox({ att, src: dataUrl })
              }
            />
          ),
        }}
      >
        {normalizeMath(text)}
      </ReactMarkdown>

      <AnimatePresence>
        {lightbox && (
          <ImageLightbox att={lightbox.att} src={lightbox.src} onClose={() => setLightbox(null)} />
        )}
      </AnimatePresence>
    </div>
  );
});
