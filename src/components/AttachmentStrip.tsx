import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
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
  const [src, setSrc] = useState<string | null>(() => (path ? previewCache.get(path) ?? null : null));
  useEffect(() => {
    if (!enabled || !path) return;
    if (previewCache.has(path)) {
      setSrc(previewCache.get(path)!);
      return;
    }
    let alive = true;
    api
      .attachmentPreview(path)
      .then((url) => {
        previewCache.set(path, url);
        if (alive) setSrc(url);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [path, enabled]);
  return src;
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

export function ImageLightbox({
  att,
  src,
  onClose,
}: {
  att: { name: string; path?: string; size?: number };
  src: string;
  onClose: () => void;
}) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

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
        <div className="lightbox-body">
          <img src={src} alt={att.name} />
        </div>
      </motion.div>
    </motion.div>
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
    <div className="media-card">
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
      <div className={compact ? "att-thumb compact" : "att-thumb"}>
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
    <div className={compact ? "att-chip compact" : "att-chip"}>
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
  const [lightbox, setLightbox] = useState<{ att: Attachment; src: string } | null>(null);

  if (!attachments || attachments.length === 0) return null;

  function handleOpen(att: Attachment, src: string | null) {
    if (att.kind === "image" && src) {
      setLightbox({ att, src });
    } else {
      void api.attachmentOpen(att.path).catch(() => {});
    }
  }

  const images = gallery ? attachments.filter((a) => a.kind === "image") : [];
  const files = gallery ? attachments.filter((a) => a.kind !== "image") : attachments;

  return (
    <>
      {gallery && images.length > 0 && (
        <div className="media-gallery">
          {images.map((att) => (
            <GalleryImageCard key={att.path} att={att} onOpen={handleOpen} />
          ))}
        </div>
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
          <ImageLightbox att={lightbox.att} src={lightbox.src} onClose={() => setLightbox(null)} />
        )}
      </AnimatePresence>
    </>
  );
}
