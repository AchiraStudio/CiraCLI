import { useEffect, useMemo, useRef, useState } from "react";
import { RefreshCw, Search, Waypoints } from "lucide-react";
import { api, ProjectGraph } from "../api";
import { usePick } from "../store";

/** Enough to show the shape of a project without turning into a hairball. */
const SHOWN = 220;
const COLORS = ["#f47b30", "#1d9e75", "#3b82f6", "#a855f7", "#e3a32c", "#ef4444", "#14b8a6", "#8b5e34"];
const colorOf = (community: number) => (community < 0 || community > 10_000 ? "#9a8f86" : COLORS[community % COLORS.length]);

interface Point {
  file: number;
  x: number;
  y: number;
  r: number;
}

/** A small force layout, run once per graph: repel all, pull linked, gather to the middle. */
function layout(graph: ProjectGraph) {
  const ids = graph.files
    .map((_, i) => i)
    .sort((a, b) => graph.files[b].degree - graph.files[a].degree)
    .slice(0, SHOWN);
  const slot = new Map(ids.map((id, i) => [id, i]));
  const points: Point[] = ids.map((file, i) => {
    // Start each subsystem in its own direction so clusters separate early.
    const c = graph.files[file].community % 12;
    const angle = (c / 12) * Math.PI * 2 + i * 0.13;
    const radius = 120 + (i % 9) * 14;
    return {
      file,
      x: Math.cos(angle) * radius,
      y: Math.sin(angle) * radius,
      r: 3 + Math.min(9, Math.sqrt(graph.files[file].degree) * 1.4),
    };
  });
  const links = graph.edges
    .map((e) => [slot.get(e.from), slot.get(e.to), e.confidence] as const)
    .filter((l): l is readonly [number, number, string] => l[0] !== undefined && l[1] !== undefined);

  for (let step = 0; step < 260; step++) {
    const cool = 1 - step / 260;
    const move = points.map(() => [0, 0]);
    for (let a = 0; a < points.length; a++) {
      for (let b = a + 1; b < points.length; b++) {
        const dx = points[a].x - points[b].x;
        const dy = points[a].y - points[b].y;
        const d2 = Math.max(dx * dx + dy * dy, 25);
        const f = 900 / d2;
        move[a][0] += dx * f;
        move[a][1] += dy * f;
        move[b][0] -= dx * f;
        move[b][1] -= dy * f;
      }
    }
    for (const [a, b] of links) {
      const dx = points[b].x - points[a].x;
      const dy = points[b].y - points[a].y;
      const d = Math.max(Math.hypot(dx, dy), 1);
      const f = ((d - 46) / d) * 0.03;
      move[a][0] += dx * f;
      move[a][1] += dy * f;
      move[b][0] -= dx * f;
      move[b][1] -= dy * f;
    }
    points.forEach((p, i) => {
      const mx = move[i][0] - p.x * 0.012;
      const my = move[i][1] - p.y * 0.012;
      const length = Math.hypot(mx, my);
      const max = 14 * cool + 0.5;
      const k = length > max ? max / length : 1;
      p.x += mx * k;
      p.y += my * k;
    });
  }
  return { points, links };
}

function GraphCanvas({ graph, match, onOpen }: { graph: ProjectGraph; match: Set<number>; onOpen: (file: number) => void }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const view = useRef({ zoom: 1, x: 0, y: 0, dragging: false, moved: 0 });
  const [hover, setHover] = useState<number | null>(null);
  const [frame, setFrame] = useState(0);
  const scene = useMemo(() => layout(graph), [graph]);

  const transform = (canvas: HTMLCanvasElement) => {
    const extent = scene.points.reduce((m, p) => Math.max(m, Math.abs(p.x), Math.abs(p.y)), 1);
    const scale = (Math.min(canvas.clientWidth, canvas.clientHeight) / (extent * 2.15)) * view.current.zoom;
    return { scale, cx: canvas.clientWidth / 2 + view.current.x, cy: canvas.clientHeight / 2 + view.current.y };
  };

  useEffect(() => {
    const canvas = ref.current!;
    const draw = () => {
      const ratio = window.devicePixelRatio || 1;
      canvas.width = canvas.clientWidth * ratio;
      canvas.height = canvas.clientHeight * ratio;
      const g = canvas.getContext("2d")!;
      g.scale(ratio, ratio);
      const style = getComputedStyle(canvas);
      const text = style.getPropertyValue("--text") || "#231a15";
      const line = style.getPropertyValue("--border-strong") || "#968071";
      const { scale, cx, cy } = transform(canvas);
      const at = (p: Point) => [cx + p.x * scale, cy + p.y * scale] as const;
      const focus = hover === null ? null : scene.points.findIndex((p) => p.file === hover);
      const near = new Set<number>();
      for (const [a, b, confidence] of scene.links) {
        const lit = focus !== null && (a === focus || b === focus);
        if (lit) near.add(a).add(b);
        g.strokeStyle = lit ? text : line;
        g.globalAlpha = lit ? 0.8 : focus === null ? 0.22 : 0.07;
        g.setLineDash(confidence === "inferred" ? [3, 3] : []);
        g.beginPath();
        g.moveTo(...at(scene.points[a]));
        g.lineTo(...at(scene.points[b]));
        g.stroke();
      }
      g.setLineDash([]);
      g.font = "11px Poppins, sans-serif";
      scene.points.forEach((p, i) => {
        const [x, y] = at(p);
        const file = graph.files[p.file];
        const dimmed = (match.size > 0 && !match.has(p.file)) || (focus !== null && i !== focus && !near.has(i));
        g.globalAlpha = dimmed ? 0.18 : 1;
        g.fillStyle = colorOf(file.community);
        g.beginPath();
        g.arc(x, y, p.r * Math.min(1.6, Math.max(0.7, view.current.zoom)), 0, Math.PI * 2);
        g.fill();
        // Label the biggest files, search hits and whatever is under the pointer.
        if (i < 14 || match.has(p.file) || i === focus || (focus !== null && near.has(i))) {
          g.fillStyle = text;
          g.fillText(file.path.split("/").pop()!, x + p.r + 3, y + 3);
        }
      });
      g.globalAlpha = 1;
    };
    draw();
    const resize = new ResizeObserver(draw);
    resize.observe(canvas);
    return () => resize.disconnect();
  }, [scene, graph, hover, match, frame]);

  const pick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const canvas = ref.current!;
    const box = canvas.getBoundingClientRect();
    const { scale, cx, cy } = transform(canvas);
    const mx = e.clientX - box.left;
    const my = e.clientY - box.top;
    const hit = scene.points.find((p) => Math.hypot(cx + p.x * scale - mx, cy + p.y * scale - my) <= p.r + 4);
    return hit?.file ?? null;
  };

  return (
    <canvas
      ref={ref}
      className="graph-canvas"
      role="img"
      aria-label="Map of how the project's files connect. The lists below give the same information."
      title={hover === null ? "Drag to move, scroll to zoom" : graph.files[hover].path}
      onWheel={(e) => {
        view.current.zoom = Math.min(8, Math.max(0.4, view.current.zoom * (e.deltaY < 0 ? 1.15 : 0.87)));
        setFrame((f) => f + 1);
      }}
      onMouseDown={() => {
        view.current.dragging = true;
        view.current.moved = 0;
      }}
      onMouseUp={(e) => {
        view.current.dragging = false;
        const file = pick(e);
        if (view.current.moved < 4 && file !== null) onOpen(file);
      }}
      onMouseLeave={() => {
        view.current.dragging = false;
        setHover(null);
      }}
      onMouseMove={(e) => {
        if (view.current.dragging) {
          view.current.x += e.movementX;
          view.current.y += e.movementY;
          view.current.moved += Math.abs(e.movementX) + Math.abs(e.movementY);
          setFrame((f) => f + 1);
        } else {
          setHover(pick(e));
        }
      }}
    />
  );
}

export default function GraphView() {
  const { graph, selectedProjectId, openFilePreview, showError } = usePick(
    "graph",
    "selectedProjectId",
    "openFilePreview",
    "showError",
  );
  const [query, setQuery] = useState("");
  const [report, setReport] = useState<string | null>(null);
  useEffect(() => setReport(null), [selectedProjectId, graph?.builtAt]);

  const q = query.trim().toLowerCase();
  const hits = useMemo(() => {
    if (!graph || q.length < 2) return [];
    const found: { file: number; label: string; line?: number }[] = [];
    graph.files.forEach((file, i) => {
      if (file.path.toLowerCase().includes(q)) found.push({ file: i, label: file.path });
      for (const s of file.symbols) {
        if (s.name.toLowerCase().includes(q)) found.push({ file: i, label: `${s.name}  ·  ${file.path}`, line: s.line });
      }
    });
    return found.slice(0, 40);
  }, [graph, q]);
  const match = useMemo(() => new Set(hits.map((h) => h.file)), [hits]);

  if (!graph) {
    return <section className="surface-card empty-state">Reading the project to build its map...</section>;
  }
  const open = (file: number) => openFilePreview(graph.files[file].path);
  const fileButton = (file: number, note: string) => (
    <li key={`${file}-${note}`}>
      <button type="button" className="graph-item" onClick={() => open(file)} title={graph.files[file].path}>
        <i style={{ background: colorOf(graph.files[file].community) }} aria-hidden="true" />
        <span className="graph-item-name">{graph.files[file].path}</span>
        <span className="muted-note">{note}</span>
      </button>
    </li>
  );

  return (
    <>
      <section className="surface-card">
        <div className="card-head">
          <div>
            <h2>
              <Waypoints size={15} aria-hidden="true" /> Code map
            </h2>
            <p className="card-sub">
              {graph.files.length} files, {graph.edges.length} links, {graph.communities.length} subsystems
              {graph.truncated ? " (first 4000 files)" : ""}. Updates when files change and every 15 seconds; a
              short version goes with every run in this project. Dashed links are inferred from names.
            </p>
          </div>
          <div className="hub-actions">
            <button
              type="button"
              className="btn-ghost"
              onClick={async () => {
                if (report !== null) return setReport(null);
                try {
                  setReport(await api.graphReport(selectedProjectId!));
                } catch (e) {
                  showError(String(e));
                }
              }}
            >
              {report === null ? "View report" : "Hide report"}
            </button>
            <button type="button" className="btn-ghost" onClick={() => api.graphRebuild().catch((e) => showError(String(e)))}>
              <RefreshCw size={13} aria-hidden="true" />
              <span>Rebuild</span>
            </button>
          </div>
        </div>
        {report !== null && <pre className="graph-report">{report}</pre>}
        <div className="search-field">
          <label htmlFor="graph-search" className="sr-only">
            Find a file or name
          </label>
          <Search size={13} aria-hidden="true" className="muted-icon" />
          <input
            id="graph-search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Find a file, function or type"
          />
        </div>
        {hits.length > 0 && (
          <ul className="graph-list graph-hits">
            {hits.map((h) => (
              <li key={h.label + (h.line ?? "")}>
                <button type="button" className="graph-item" onClick={() => open(h.file)}>
                  <span className="graph-item-name">{h.label}</span>
                  {h.line && <span className="muted-note">line {h.line}</span>}
                </button>
              </li>
            ))}
          </ul>
        )}
        <GraphCanvas graph={graph} match={match} onOpen={open} />
      </section>

      <div className="graph-columns">
        <section className="surface-card">
          <h2>Hubs</h2>
          <ul className="graph-list">{graph.hubs.map((f) => fileButton(f, `${graph.files[f].degree} links`))}</ul>
        </section>
        <section className="surface-card">
          <h2>Most used names</h2>
          <ul className="graph-list">
            {graph.godSymbols.map((s) => (
              <li key={s.name}>
                <button type="button" className="graph-item" onClick={() => open(s.file)} title={graph.files[s.file].path}>
                  <span className="graph-item-name">{s.name}</span>
                  <span className="muted-note">{s.referencedBy} files</span>
                </button>
              </li>
            ))}
          </ul>
        </section>
        <section className="surface-card">
          <h2>Subsystems</h2>
          <ul className="graph-list">
            {graph.communities.slice(0, 14).map((c) => (
              <li key={c.id}>
                <button type="button" className="graph-item" onClick={() => open(c.files[0])}>
                  <i style={{ background: colorOf(c.id) }} aria-hidden="true" />
                  <span className="graph-item-name">{c.name}</span>
                  <span className="muted-note">{c.size} files</span>
                </button>
              </li>
            ))}
          </ul>
        </section>
        {graph.surprises.length > 0 && (
          <section className="surface-card">
            <h2>Surprising links</h2>
            <p className="card-sub">The only connection between two subsystems.</p>
            <ul className="graph-list">
              {graph.surprises.map((e) => {
                const edge = graph.edges[e];
                const name = (i: number) => graph.files[i].path.split("/").pop();
                return (
                  <li key={e}>
                    <button type="button" className="graph-item" onClick={() => open(edge.from)}>
                      <span className="graph-item-name">
                        {name(edge.from)} → {name(edge.to)}
                      </span>
                      <span className="muted-note">{edge.confidence}</span>
                    </button>
                  </li>
                );
              })}
            </ul>
          </section>
        )}
      </div>
    </>
  );
}
