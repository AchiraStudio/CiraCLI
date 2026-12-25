import { ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "motion/react";
import {
  Clipboard,
  Copy,
  ExternalLink,
  FileSymlink,
  Files,
  FolderOpen,
  Image as ImageIcon,
  Globe,
  Plus,
  RefreshCw,
  Scissors,
  Search,
  Settings,
  SlidersHorizontal,
  SunMoon,
  TextSelect,
} from "lucide-react";
import { api, errorMessage } from "../api";
import { useStore } from "../store";
import { tools } from "../tools-api";
import { spring } from "../ui/motion";
import { isRemote } from "../remote-bridge";

interface MenuState {
  x: number;
  y: number;
  selectedText: string;
  editable: HTMLInputElement | HTMLTextAreaElement | null;
  hasSelectionInEditable: boolean;
  /** What was right-clicked, when it is a picture or a file. */
  image: HTMLImageElement | null;
  file: { path: string } | { project: string; rel: string } | null;
}

function fileAt(target: Element | null | undefined): MenuState["file"] {
  const el = target?.closest<HTMLElement>("[data-ctx-file], [data-ctx-rel]");
  if (!el) return null;
  const { ctxFile, ctxRel, ctxProject } = el.dataset;
  if (ctxFile) return { path: ctxFile };
  const project = ctxProject ?? useStore.getState().selectedProjectId;
  return ctxRel && project ? { project, rel: ctxRel } : null;
}

/** The picture under the pointer, also when an overlay on its card was hit. */
function imageAt(target: Element | null | undefined) {
  const box = target?.closest("[data-ctx-file], [data-ctx-rel], .md-img-wrap");
  const img = target?.closest("img") ?? box?.querySelector("img") ?? null;
  return img?.src.startsWith("data:image/") ? img : null;
}

/** The clipboard takes PNG only, whatever the picture was. */
function copyImage(img: HTMLImageElement) {
  const png = new Promise<Blob>((resolve, reject) => {
    const canvas = document.createElement("canvas");
    canvas.width = img.naturalWidth || img.width;
    canvas.height = img.naturalHeight || img.height;
    canvas.getContext("2d")?.drawImage(img, 0, 0, canvas.width, canvas.height);
    canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new Error("Could not read that picture."))), "image/png");
  });
  return navigator.clipboard.write([new ClipboardItem({ "image/png": png })]);
}

function report(work: Promise<unknown>, done?: string) {
  work.then(
    () => done && useStore.setState({ notice: done }),
    (e) => useStore.setState({ error: errorMessage(e) }),
  );
}

function setReactValue(el: HTMLInputElement | HTMLTextAreaElement, next: string) {
  const proto =
    el instanceof HTMLTextAreaElement
      ? HTMLTextAreaElement.prototype
      : HTMLInputElement.prototype;
  const setter = Object.getOwnPropertyDescriptor(proto, "value")?.set;
  if (setter) setter.call(el, next);
  else el.value = next;
  el.dispatchEvent(new Event("input", { bubbles: true }));
}

function replaceSelection(el: HTMLInputElement | HTMLTextAreaElement, insert: string) {
  const start = el.selectionStart ?? el.value.length;
  const end = el.selectionEnd ?? el.value.length;
  const next = el.value.slice(0, start) + insert + el.value.slice(end);
  setReactValue(el, next);
  const caret = start + insert.length;
  requestAnimationFrame(() => {
    el.focus();
    el.setSelectionRange(caret, caret);
  });
}

export default function ContextMenu() {
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [pos, setPos] = useState<{ left: number; top: number }>({ left: 0, top: 0 });
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const onContext = (e: MouseEvent) => {
      if (e.shiftKey || isRemote || (e.target as HTMLElement).closest?.(".xterm")) return;
      e.preventDefault();

      const target = e.target as HTMLElement | null;
      const editable =
        target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement
          ? target
          : (target?.closest("input, textarea") as HTMLInputElement | HTMLTextAreaElement | null);
      const isEditable =
        editable && !editable.readOnly && !editable.disabled ? editable : null;

      const hasSelectionInEditable = Boolean(
        isEditable &&
          isEditable.selectionStart !== null &&
          isEditable.selectionEnd !== null &&
          isEditable.selectionEnd > isEditable.selectionStart,
      );

      const selectedText = isEditable
        ? isEditable.value.slice(isEditable.selectionStart ?? 0, isEditable.selectionEnd ?? 0)
        : window.getSelection()?.toString() ?? "";

      setMenu({
        x: e.clientX,
        y: e.clientY,
        selectedText,
        editable: isEditable,
        hasSelectionInEditable,
        image: imageAt(target),
        file: fileAt(target),
      });
      setPos({ left: e.clientX, top: e.clientY });
    };

    const close = () => setMenu(null);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setMenu(null);
    };

    const onDown = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) close();
    };

    window.addEventListener("contextmenu", onContext);
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    window.addEventListener("resize", close);
    window.addEventListener("scroll", close, true);
    return () => {
      window.removeEventListener("contextmenu", onContext);
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("resize", close);
      window.removeEventListener("scroll", close, true);
    };
  }, []);

  useLayoutEffect(() => {
    if (!menu || !ref.current) return;
    const rect = ref.current.getBoundingClientRect();
    const pad = 8;
    const left =
      menu.x + rect.width + pad > window.innerWidth
        ? Math.max(pad, window.innerWidth - rect.width - pad)
        : menu.x;
    const top =
      menu.y + rect.height + pad > window.innerHeight
        ? Math.max(pad, menu.y - rect.height)
        : menu.y;
    setPos({ left, top });
  }, [menu]);

  const s = useStore.getState();

  function run(fn: () => void) {
    setMenu(null);
    fn();
  }

  const item = (icon: ReactNode, label: string, action: () => void) => (
    <button type="button" role="menuitem" className="ctx-item" onClick={() => run(action)}>
      <span className="ctx-left">
        {icon}
        <span>{label}</span>
      </span>
    </button>
  );

  const fileItems = () => {
    const { image, file } = menu!;
    return (
      <>
        {image && item(<ImageIcon size={13} aria-hidden="true" />, "Copy image", () => report(copyImage(image), "Image copied."))}
        {file && (
          <>
            {item(<Files size={13} aria-hidden="true" />, "Copy file", () =>
              report(
                "path" in file ? api.attachmentCopy(file.path) : api.projectCopyFile(file.project, file.rel),
                "File copied.",
              ),
            )}
            {item(<FileSymlink size={13} aria-hidden="true" />, "Copy path", () =>
              report(
                "path" in file
                  ? navigator.clipboard.writeText(file.path)
                  : tools.fullPath(file.project, file.rel).then((path) => navigator.clipboard.writeText(path)),
                "Path copied.",
              ),
            )}
            {"path" in file
              ? item(<ExternalLink size={13} aria-hidden="true" />, "Open", () => report(api.attachmentOpen(file.path)))
              : item(<FolderOpen size={13} aria-hidden="true" />, "Show in folder", () =>
                  report(tools.reveal(file.project, file.rel)),
                )}
          </>
        )}
      </>
    );
  };

  return createPortal(
    <AnimatePresence>
      {menu && (
        <motion.div
          ref={ref}
          className="ctx-menu"
          role="menu"
          style={{ left: pos.left, top: pos.top }}
          initial={{ opacity: 0, scale: 0.94 }}
          animate={{ opacity: 1, scale: 1 }}
          exit={{ opacity: 0, scale: 0.96, transition: { duration: 0.1 } }}
          transition={spring}
        >
          {menu.image || menu.file ? (
            fileItems()
          ) : (
            <>
              {menu.editable && (
                <>
                  {menu.hasSelectionInEditable && (
                    <button
                      type="button"
                      role="menuitem"
                      className="ctx-item"
                      onClick={() =>
                        run(() => {
                          const el = menu.editable!;
                          void navigator.clipboard.writeText(menu.selectedText);
                          replaceSelection(el, "");
                        })
                      }
                    >
                      <span className="ctx-left">
                        <Scissors size={13} aria-hidden="true" />
                        <span>Cut</span>
                      </span>
                      <span className="ctx-hint">Ctrl+X</span>
                    </button>
                  )}
                  {(menu.selectedText.length > 0) && (
                    <button
                      type="button"
                      role="menuitem"
                      className="ctx-item"
                      onClick={() => run(() => void navigator.clipboard.writeText(menu.selectedText))}
                    >
                      <span className="ctx-left">
                        <Copy size={13} aria-hidden="true" />
                        <span>Copy</span>
                      </span>
                      <span className="ctx-hint">Ctrl+C</span>
                    </button>
                  )}
                  <button
                    type="button"
                    role="menuitem"
                    className="ctx-item"
                    onClick={() =>
                      run(() => {
                        const el = menu.editable!;
                        void navigator.clipboard.readText().then((txt) => {
                          if (txt) replaceSelection(el, txt);
                        }).catch(() => {});
                      })
                    }
                  >
                    <span className="ctx-left">
                      <Clipboard size={13} aria-hidden="true" />
                      <span>Paste</span>
                    </span>
                    <span className="ctx-hint">Ctrl+V</span>
                  </button>
                  <button
                    type="button"
                    role="menuitem"
                    className="ctx-item"
                    onClick={() =>
                      run(() => {
                        const el = menu.editable!;
                        el.focus();
                        el.select();
                      })
                    }
                  >
                    <span className="ctx-left">
                      <TextSelect size={13} aria-hidden="true" />
                      <span>Select all</span>
                    </span>
                    <span className="ctx-hint">Ctrl+A</span>
                  </button>
                  <div className="ctx-sep" role="separator" />
                </>
              )}

              {!menu.editable && menu.selectedText.length > 0 && (
                <>
                  <button
                    type="button"
                    role="menuitem"
                    className="ctx-item"
                    onClick={() => run(() => void navigator.clipboard.writeText(menu.selectedText))}
                  >
                    <span className="ctx-left">
                      <Copy size={13} aria-hidden="true" />
                      <span>Copy selection</span>
                    </span>
                    <span className="ctx-hint">Ctrl+C</span>
                  </button>
                  <div className="ctx-sep" role="separator" />
                </>
              )}

              <button
                type="button"
                role="menuitem"
                className="ctx-item"
                onClick={() => run(() => s.newChat())}
              >
                <span className="ctx-left">
                  <Plus size={13} aria-hidden="true" />
                  <span>New chat</span>
                </span>
                <span className="ctx-hint">Ctrl+N</span>
              </button>

              <button
                type="button"
                role="menuitem"
                className="ctx-item"
                onClick={() => run(() => s.setPalette("all"))}
              >
                <span className="ctx-left">
                  <Search size={13} aria-hidden="true" />
                  <span>Command palette</span>
                </span>
                <span className="ctx-hint">Ctrl+K</span>
              </button>

              <button
                type="button"
                role="menuitem"
                className="ctx-item"
                onClick={() => run(() => s.setModelModalOpen(true))}
              >
                <span className="ctx-left">
                  <SlidersHorizontal size={13} aria-hidden="true" />
                  <span>Choose agent &amp; model</span>
                </span>
                <span className="ctx-hint">Ctrl+M</span>
              </button>

              {!isRemote && <button
                type="button"
                role="menuitem"
                className="ctx-item"
                onClick={() => run(() => s.setRemoteModalOpen(true))}
              >
                <span className="ctx-left">
                  <Globe size={13} aria-hidden="true" />
                  <span>Remote Control</span>
                </span>
                <span className="ctx-hint">/rc</span>
              </button>}

              <div className="ctx-sep" role="separator" />

              <button
                type="button"
                role="menuitem"
                className="ctx-item"
                onClick={() => run(() => s.toggleTheme())}
              >
                <span className="ctx-left">
                  <SunMoon size={13} aria-hidden="true" />
                  <span>{s.theme === "light" ? "Dark mode" : "Light mode"}</span>
                </span>
              </button>

              <button
                type="button"
                role="menuitem"
                className="ctx-item"
                onClick={() => run(() => s.setCenterView("settings"))}
              >
                <span className="ctx-left">
                  <Settings size={13} aria-hidden="true" />
                  <span>Settings</span>
                </span>
                <span className="ctx-hint">Ctrl+,</span>
              </button>

              <button
                type="button"
                role="menuitem"
                className="ctx-item"
                onClick={() => run(() => window.location.reload())}
              >
                <span className="ctx-left">
                  <RefreshCw size={13} aria-hidden="true" />
                  <span>Reload window</span>
                </span>
              </button>
            </>
          )}
        </motion.div>
      )}
    </AnimatePresence>,
    document.body,
  );
}
