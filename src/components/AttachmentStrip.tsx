import { createContext, ReactNode, useContext, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "motion/react";
import {
  ChevronLeft,
  ChevronRight,
  ExternalLink,
  File,
  FileAudio,
  FileText,
  FileVideo,
  Image as ImageIcon,
  Maximize2,
  X,
} from "lucide-react";
import { api, Attachment } from "../api";
import { spring } from "../ui/motion";

const previewCache = new Map<string, string>();

export function formatFileSize(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function useImagePreview(path: string | null, enabled = true) {
  const [, loaded] = useState("");
  useEffect(() => {
    if (!enabled || !path || previewCache.has(path)) return;
    let alive = true;
    api
      .attachmentPreview(path)
      .then((url) => {
        previewCache.set(path, url);
        if (alive) loaded(path);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [path, enabled]);
  // Read from the cache, so a viewer moving on never shows the previous picture.
  return path ? previewCache.get(path) ?? null : null;
}

function AttachmentIcon({ kind }: { kind: string }) {
  switch (kind) {
    case "image":
      return <ImageIcon size={15} aria-hidden="true" />;
    case "video":
      return <FileVideo size={15} aria-hidden="true" />;
    case "audio":
      return <FileAudio size={15} aria-hidden="true" />;
    case "pdf":
    case "text":
      return <FileText size={15} aria-hidden="true" />;
    default:
      return <File size={15} aria-hidden="true" />;
  }
}

type Picture = { name: string; path?: string; size?: number };

export function ImageLightbox({
  att,
  src,
  onClose,
  onStep,
  position,
}: {
  att: Picture;
  src: string | null;
  onClose: () => void;
  /** Present when there are other pictures to move to. */
  onStep?: (by: number) => void;
  position?: string;
}) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
      if (e.key === "ArrowLeft") onStep?.(-1);
      if (e.key === "ArrowRight") onStep?.(1);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose, onStep]);

  return (
    <motion.div
      className="lightbox-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label={att.name}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      onClick={onClose}
    >
      <motion.div
        className="lightbox-card"
        initial={{ opacity: 0, scale: 0.94 }}
        animate={{ opacity: 1, scale: 1 }}
        exit={{ opacity: 0, scale: 0.96 }}
        transition={spring}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="lightbox-head">
          <span className="lightbox-title">
            {position ? `${position} · ` : ""}
            {att.name}
            {att.size ? ` · ${formatFileSize(att.size)}` : ""}
          </span>
          <div className="lightbox-actions">
            {att.path && (
              <button
                type="button"
                className="icon-btn"
                title="Open in default app"
                aria-label="Open in default app"
                onClick={() => void api.attachmentOpen(att.path!).catch(() => {})}
              >
                <ExternalLink size={14} aria-hidden="true" />
              </button>
            )}
            <button type="button" className="icon-btn" aria-label="Close preview" onClick={onClose}>
              <X size={16} aria-hidden="true" />
            </button>
          </div>
        </div>
        <div className="lightbox-body" data-ctx-file={att.path}>
          {onStep && (
            <button type="button" className="gallery-arrow left" aria-label="Previous picture" onClick={() => onStep(-1)}>
              <ChevronLeft size={18} aria-hidden="true" />
            </button>
          )}
          {src ? <img src={src} alt={att.name} /> : <ImageIcon size={28} aria-hidden="true" />}
          {onStep && (
            <button type="button" className="gallery-arrow right" aria-label="Next picture" onClick={() => onStep(1)}>
              <ChevronRight size={18} aria-hidden="true" />
            </button>
          )}
        </div>
      </motion.div>
    </motion.div>
  );
}

type OpenPicture = (att: Picture, src: string) => void;

const GalleryContext = createContext<OpenPicture | null>(null);

function Viewer({
  images,
  picked,
  onPick,
}: {
  images: Picture[];
  picked: { att: Picture; src: string };
  onPick: (next: { att: Picture; src: string } | null) => void;
}) {
  const at = images.findIndex((a) => a.path === picked.att.path);
  const att = at < 0 ? picked.att : images[at];
  const loaded = useImagePreview(att.path ?? null);
  const src = loaded ?? (att.path === picked.att.path ? picked.src : null);
  const step =
    at >= 0 && images.length > 1
      ? (by: number) => {
          const next = images[(at + by + images.length) % images.length];
          onPick({ att: next, src: previewCache.get(next.path!) ?? "" });
        }
      : undefined;
  return (
    <ImageLightbox
      att={att}
      src={src || null}
      onClose={() => onPick(null)}
      onStep={step}
      position={step ? `${at + 1} of ${images.length}` : undefined}
    />
  );
}

/**
 * One full-size viewer for everything inside: the arrows move through `images`,
 * wherever in the message each one is shown.
 */
export function ResponseGallery({ images, children }: { images: Attachment[]; children: ReactNode }) {
  const [picked, setPicked] = useState<{ att: Picture; src: string } | null>(null);
  const pictures = images.filter((a) => a.kind === "image");
  return (
    <GalleryContext.Provider value={(att, src) => setPicked({ att, src })}>
      {children}
      {createPortal(
        <AnimatePresence>
          {picked && <Viewer images={pictures} picked={picked} onPick={setPicked} />}
        </AnimatePresence>,
        document.body,
      )}
    </GalleryContext.Provider>
  );
}

export const useOpenPicture = () => useContext(GalleryContext);

/** A row of pictures that scrolls sideways, with an arrow on each side that has more. */
function PictureRow({ children }: { children: ReactNode }) {
  const row = useRef<HTMLDivElement>(null);
  const [more, setMore] = useState({ left: false, right: false });
  const measure = () => {
    const el = row.current;
    if (!el) return;
    const left = el.scrollLeft > 2;
    const right = el.scrollLeft + el.clientWidth < el.scrollWidth - 2;
    setMore((m) => (m.left === left && m.right === right ? m : { left, right }));
  };
  useEffect(() => {
    measure();
    const el = row.current;
    if (!el) return;
    const watch = new ResizeObserver(measure);
    watch.observe(el);
    return () => watch.disconnect();
  });
  const move = (by: number) =>
    row.current?.scrollBy({ left: by * row.current.clientWidth * 0.85, behavior: "smooth" });
  return (
    <div className="media-row">
      <div className="media-gallery" ref={row} onScroll={measure}>
        {children}
      </div>
      {more.left && (
        <button type="button" className="gallery-arrow left" aria-label="Scroll pictures left" onClick={() => move(-1)}>
          <ChevronLeft size={18} aria-hidden="true" />
        </button>
      )}
      {more.right && (
        <button type="button" className="gallery-arrow right" aria-label="Scroll pictures right" onClick={() => move(1)}>
          <ChevronRight size={18} aria-hidden="true" />
        </button>
      )}
    </div>
  );
}

function GalleryImageCard({
  att,
  onOpen,
}: {
  att: Attachment;
  onOpen: (att: Attachment, src: string | null) => void;
}) {
  const src = useImagePreview(att.path, true);
  return (
    <div className="media-card" data-ctx-file={att.path}>
      <button
        type="button"
        className="media-card-preview"
        onClick={() => onOpen(att, src)}
        title={`View ${att.name}`}
      >
        {src ? <img src={src} alt={att.name} draggable={false} /> : <ImageIcon size={22} aria-hidden="true" />}
        <span className="media-card-zoom" aria-hidden="true">
          <Maximize2 size={13} />
        </span>
      </button>
      <div className="media-card-foot">
        <span className="media-card-name" title={att.name}>
          {att.name}
        </span>
        <span className="media-card-size">{formatFileSize(att.size)}</span>
        <button
          type="button"
          className="mini-icon"
          title="Open in default app"
          aria-label={`Open ${att.name}`}
          onClick={() => void api.attachmentOpen(att.path).catch(() => {})}
        >
          <ExternalLink size={12} aria-hidden="true" />
        </button>
      </div>
    </div>
  );
}

function Thumb({
  att,
  compact,
  onOpen,
  onRemove,
}: {
  att: Attachment;
  compact?: boolean;
  onOpen: (att: Attachment, src: string | null) => void;
  onRemove?: () => void;
}) {
  const isImg = att.kind === "image";
  const src = useImagePreview(att.path, isImg);

  if (isImg) {
    return (
      <div className={compact ? "att-thumb compact" : "att-thumb"} data-ctx-file={att.path}>
        <button
          type="button"
          className="att-thumb-btn"
          onClick={() => onOpen(att, src)}
          title={`${att.name} (${formatFileSize(att.size)})`}
        >
          {src ? <img src={src} alt={att.name} draggable={false} /> : <ImageIcon size={18} aria-hidden="true" />}
        </button>
        {onRemove && (
          <button
            type="button"
            className="att-remove"
            onClick={onRemove}
            aria-label={`Remove ${att.name}`}
            title="Remove"
          >
            <X size={11} aria-hidden="true" />
          </button>
        )}
      </div>
    );
  }

  return (
    <div className={compact ? "att-chip compact" : "att-chip"} data-ctx-file={att.path}>
      <button
        type="button"
        className="att-chip-btn"
        onClick={() => onOpen(att, null)}
        title={`${att.name} (${formatFileSize(att.size)})`}
      >
        <AttachmentIcon kind={att.kind} />
        <span className="att-name">{att.name}</span>
        <span className="att-size">{formatFileSize(att.size)}</span>
      </button>
      {onRemove && (
        <button
          type="button"
          className="att-remove"
          onClick={onRemove}
          aria-label={`Remove ${att.name}`}
          title="Remove"
        >
          <X size={11} aria-hidden="true" />
        </button>
      )}
    </div>
  );
}

export default function AttachmentStrip({
  attachments,
  compact,
  gallery,
  onRemove,
}: {
  attachments: Attachment[];
  compact?: boolean;
  gallery?: boolean;
  onRemove?: (path: string) => void;
}) {
  const [lightbox, setLightbox] = useState<{ att: Picture; src: string } | null>(null);
  const openInGallery = useOpenPicture();

  if (!attachments || attachments.length === 0) return null;

  function handleOpen(att: Attachment, src: string | null) {
    if (att.kind === "image" && src) {
      if (openInGallery) openInGallery(att, src);
      else setLightbox({ att, src });
    } else {
      void api.attachmentOpen(att.path).catch(() => {});
    }
  }

  const images = gallery ? attachments.filter((a) => a.kind === "image") : [];
  const files = gallery ? attachments.filter((a) => a.kind !== "image") : attachments;

  return (
    <>
      {gallery && images.length > 0 && (
        <PictureRow>
          {images.map((att) => (
            <GalleryImageCard key={att.path} att={att} onOpen={handleOpen} />
          ))}
        </PictureRow>
      )}

      {files.length > 0 && (
        <div className={compact ? "att-strip compact" : "att-strip"}>
          {files.map((att) => (
            <Thumb
              key={att.path}
              att={att}
              compact={compact}
              onOpen={handleOpen}
              onRemove={onRemove ? () => onRemove(att.path) : undefined}
            />
          ))}
        </div>
      )}

      <AnimatePresence>
        {lightbox && (
          <Viewer images={attachments.filter((a) => a.kind === "image")} picked={lightbox} onPick={setLightbox} />
        )}
      </AnimatePresence>
    </>
  );
}
