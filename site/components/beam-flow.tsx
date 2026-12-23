"use client"

// A small flowchart: boxes in columns (or rows), joined by Magic UI beams.
// Used from MDX instead of Mermaid for simple flowcharts.
//
// It never scrolls: the layout is chosen from the width it is given.
// - "LR" keeps the author's columns side by side when they all fit;
// - when they don't, the columns are cut into bands of k columns stacked one
//   under the other (k as large as fits, the bands balanced);
// - when not even two columns fit, it is drawn as "TB": each column becomes a
//   row, and the nodes of a row wrap onto several lines.
// "TB" from the author is always drawn as TB: its rows wrap, so it always fits.
// After each layout the nodes are measured, the beams are redrawn, and each edge
// label is put on its beam where it covers no node and no other label.
import * as React from "react"
import { useReducedMotion } from "motion/react"

import { cn } from "@/lib/utils"
import { AnimatedBeam } from "@/components/magicui/animated-beam"

export type BeamFlowNode = { id: string; label: string; note?: string }
export type BeamFlowEdge = [from: string, to: string, label?: string]

export interface BeamFlowProps {
  /** "LR": columns from left to right (default). "TB": rows from top to bottom. */
  direction?: "LR" | "TB"
  /** Each inner array is one column (LR) or one row (TB), in order. */
  columns: BeamFlowNode[][]
  /** [from, to, label?] */
  edges: BeamFlowEdge[]
  caption?: string
}

type Point = { x: number; y: number }
type Rect = { x: number; y: number; w: number; h: number }

/** Columns side by side, `perBand` columns a band; or the columns drawn as wrapping rows. */
type Layout =
  | { kind: "bands"; perBand: number; gap: number; nodeMax: number; compact: boolean }
  | { kind: "rows"; nodeMax: number }

const PAD = 16 // p-4
const NODE_MIN = 112 // a node never gets narrower (text-xs: ~13 characters a line)
const NODE_MAX = 208
const COMPACT_BELOW = 152 // nodes narrower than this use text-xs
const CHAR_PX = 6.5 // average width of a text-xs character
const TB_LABEL_MAX = 176

/** Space between two columns: enough for the longest edge label on `lines` lines. */
function columnGap(maxLabelChars: number, lines: number, max: number) {
  if (maxLabelChars === 0) return 48
  return Math.min(max, Math.max(56, Math.ceil(maxLabelChars / lines) * CHAR_PX + 20))
}

/** How many columns of NODE_MIN fit side by side in `width`. */
function fitting(width: number, gap: number) {
  return Math.floor((width - 2 * PAD + gap) / (NODE_MIN + gap))
}

function chooseLayout(
  width: number | null,
  direction: "LR" | "TB",
  n: number,
  maxLabelChars: number,
  cap: number
): Layout {
  if (direction === "TB") {
    return { kind: "rows", nodeMax: width ? Math.min(NODE_MAX, width - 2 * PAD) : NODE_MAX }
  }
  const wide = columnGap(maxLabelChars, 2, 128)
  const narrow = columnGap(maxLabelChars, 3, 104)
  if (width === null) {
    // Before the first measure (server render): the author's layout.
    return { kind: "bands", perBand: n, gap: wide, nodeMax: NODE_MAX, compact: false }
  }
  // Labels on two lines when the columns fit that way, on three otherwise.
  const k = Math.min(n, cap, fitting(width, Math.min(n, cap) <= fitting(width, wide) ? wide : narrow))
  if (k < 1 || (k < 2 && n > 1)) {
    return { kind: "rows", nodeMax: Math.min(NODE_MAX, width - 2 * PAD) }
  }
  const bands = Math.ceil(n / k)
  const perBand = Math.ceil(n / bands)
  // Balanced bands may hold fewer columns than fit: give their labels room again.
  const gap = perBand <= fitting(width, wide) ? wide : narrow
  const nodeWidth = Math.floor((width - 2 * PAD - (perBand - 1) * gap) / perBand)
  return {
    kind: "bands",
    perBand,
    gap,
    nodeMax: Math.min(NODE_MAX, nodeWidth),
    compact: nodeWidth < COMPACT_BELOW,
  }
}

function chunk<T>(items: T[], size: number): T[][] {
  const out: T[][] = []
  for (let i = 0; i < items.length; i += size) out.push(items.slice(i, i + size))
  return out
}

/** Two beams between the same pair are bent apart: -1, 0 or 1. */
function sideOf(edges: BeamFlowEdge[], i: number) {
  const [from, to] = edges[i]
  const pairIndex = edges.findIndex(([f, t]) => f === to && t === from)
  return pairIndex < 0 ? 0 : pairIndex > i ? -1 : 1
}

/** The beam's curve, as AnimatedBeam draws it: a quadratic from a to b. */
function beamShape(rows: boolean, side: number, a: Point, b: Point) {
  // AnimatedBeam bends on y only: bands keep their natural curve; rows are drawn straight.
  const curvature = rows ? -(b.y - a.y) / 2 : side * 24
  const xOffset = rows ? side * 10 : 0
  return { curvature, xOffset }
}

function pointOn(t: number, a: Point, b: Point, curvature: number, xOffset: number): Point {
  const ax = a.x + xOffset
  const bx = b.x + xOffset
  const cx = (ax + bx) / 2
  const cy = a.y - curvature
  const u = 1 - t
  return {
    x: u * u * ax + 2 * u * t * cx + t * t * bx,
    y: u * u * a.y + 2 * u * t * cy + t * t * b.y,
  }
}

function overlap(r: Rect, s: Rect) {
  const w = Math.min(r.x + r.w, s.x + s.w) - Math.max(r.x, s.x)
  const h = Math.min(r.y + r.h, s.y + s.h) - Math.max(r.y, s.y)
  return w > 0 && h > 0 ? w * h : 0
}

// Where on the beam a label may go, the middle first.
const ALONG = [0.5, 0.4, 0.6, 0.32, 0.68, 0.25, 0.75, 0.18, 0.82]

export function BeamFlow({ direction = "LR", columns, edges, caption }: BeamFlowProps) {
  const reduced = useReducedMotion()
  const outerRef = React.useRef<HTMLDivElement>(null)
  const containerRef = React.useRef<HTMLDivElement>(null)
  const nodes = React.useMemo(() => columns.flat(), [columns])
  const labels = React.useMemo(
    () => Object.fromEntries(nodes.map((n) => [n.id, n.label.replace(/\n/g, " ")])),
    [nodes]
  )
  const refs = React.useMemo(
    () => Object.fromEntries(nodes.map((n) => [n.id, React.createRef<HTMLDivElement>()])),
    [nodes]
  )
  const labelRefs = React.useMemo(
    () => edges.map(() => React.createRef<HTMLSpanElement>()),
    [edges]
  )
  const maxLabelChars = React.useMemo(
    () => Math.max(0, ...edges.map(([, , label]) => label?.length ?? 0)),
    [edges]
  )

  // The width we are given, and the most columns a band may hold at that width
  // (lowered when a layout that should fit is measured wider than the space).
  const [width, setWidth] = React.useState<number | null>(null)
  const [cap, setCap] = React.useState<{ width: number; perBand: number } | null>(null)
  const maxPerBand = cap && cap.width === width ? cap.perBand : Infinity
  const layout = chooseLayout(width, direction, columns.length, maxLabelChars, maxPerBand)
  const rows = layout.kind === "rows"
  const layoutKey =
    layout.kind === "rows" ? `rows-${layout.nodeMax}` : `bands-${layout.perBand}-${layout.gap}-${layout.nodeMax}`

  React.useLayoutEffect(() => {
    const outer = outerRef.current
    if (!outer) return
    setWidth(Math.floor(outer.clientWidth))
    const observer = new ResizeObserver(([entry]) => setWidth(Math.floor(entry.contentRect.width)))
    observer.observe(outer)
    return () => observer.disconnect()
  }, [])

  const [geometry, setGeometry] = React.useState<{
    key: string
    centers: Record<string, Point>
    labels: (Point | null)[]
  } | null>(null)

  // Measure the nodes once laid out: their centers for the beams, then a place for each label.
  React.useLayoutEffect(() => {
    const container = containerRef.current
    if (!container) return
    const measure = () => {
      const box = container.getBoundingClientRect()
      const rects: Record<string, Rect> = {}
      const centers: Record<string, Point> = {}
      let tooWide = false
      for (const [id, ref] of Object.entries(refs)) {
        const r = ref.current?.getBoundingClientRect()
        if (!r) continue
        rects[id] = { x: r.left - box.left - 4, y: r.top - box.top - 4, w: r.width + 8, h: r.height + 8 }
        centers[id] = { x: r.left - box.left + r.width / 2, y: r.top - box.top + r.height / 2 }
        if (r.right > box.right + 0.5 || r.left < box.left - 0.5) tooWide = true
      }
      if (tooWide && width !== null && layout.kind === "bands") {
        // Should not happen (the layout is chosen to fit), but never scroll: fewer columns a band.
        setCap({ width, perBand: layout.perBand - 1 })
        return
      }
      const taken: Rect[] = []
      const placed = edges.map(([from, to, label], i) => {
        const el = labelRefs[i].current
        const a = centers[from]
        const b = centers[to]
        if (!label || !el || !a || !b) return null
        const w = el.offsetWidth
        const h = el.offsetHeight
        const side = sideOf(edges, i)
        const { curvature, xOffset } = beamShape(rows, side, a, b)
        let best: Rect | null = null
        let bestCost = Infinity
        for (const t of ALONG) {
          const p = pointOn(t, a, b, curvature, xOffset)
          // A pair of vertical beams: each label beside its own beam.
          let x = rows && side ? (side < 0 ? p.x - 6 - w : p.x + 6) : p.x - w / 2
          let y = p.y - h / 2
          x = Math.max(0, Math.min(x, box.width - w))
          y = Math.max(0, Math.min(y, box.height - h))
          const rect = { x, y, w, h }
          let cost = 0
          for (const r of Object.values(rects)) cost += overlap(rect, r)
          for (const r of taken) cost += overlap(rect, r)
          if (cost < bestCost) {
            best = rect
            bestCost = cost
          }
          if (cost === 0) break
        }
        if (best) taken.push(best)
        return best ? { x: best.x, y: best.y } : null
      })
      setGeometry({ key: layoutKey, centers, labels: placed })
    }
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(container)
    for (const ref of Object.values(refs)) if (ref.current) observer.observe(ref.current)
    return () => observer.disconnect()
    // layoutKey carries everything of `layout` the measure reads.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [refs, labelRefs, edges, layoutKey, width])

  const centers = geometry?.key === layoutKey ? geometry.centers : {}
  const labelAt = geometry?.key === layoutKey ? geometry.labels : []
  const compact = layout.kind === "bands" && layout.compact
  const labelMax = layout.kind === "bands" ? Math.max(72, layout.gap - 8) : TB_LABEL_MAX
  const groups = layout.kind === "bands" ? chunk(columns, layout.perBand) : [columns]

  const node = (n: BeamFlowNode) => (
    <div
      key={n.id}
      ref={refs[n.id]}
      style={{ maxWidth: layout.nodeMax, minWidth: Math.min(NODE_MIN, layout.nodeMax) }}
      className={cn(
        "relative z-10 rounded-lg border bg-background text-center break-words whitespace-pre-line text-foreground shadow-sm",
        compact ? "px-2 py-1.5 text-xs" : "px-3 py-2 text-sm"
      )}
    >
      {n.label}
      {n.note ? (
        <span className={cn("mt-0.5 block text-muted-foreground", compact ? "text-[11px]" : "text-xs")}>
          {n.note}
        </span>
      ) : null}
    </div>
  )

  return (
    <figure className="not-typeset my-6 flex flex-col items-center gap-2">
      <div ref={outerRef} className="w-full overflow-x-clip">
        <div
          ref={containerRef}
          className="relative flex w-full flex-col p-4"
          style={{ rowGap: maxLabelChars ? 64 : 56 }}
        >
          {layout.kind === "bands"
            ? groups.map((band, b) => (
                <div
                  key={b}
                  className="flex w-full flex-row items-center justify-around"
                  style={{ columnGap: layout.gap }}
                >
                  {band.map((column, i) => (
                    <div key={i} className="flex flex-col items-center justify-center gap-y-10">
                      {column.map(node)}
                    </div>
                  ))}
                </div>
              ))
            : columns.map((row, i) => (
                <div key={i} className="flex flex-row flex-wrap items-center justify-center gap-x-8 gap-y-4">
                  {row.map(node)}
                </div>
              ))}

          {edges.map(([from, to, label], i) => {
            const a = centers[from]
            const b = centers[to]
            const side = sideOf(edges, i)
            const { curvature, xOffset } = a && b ? beamShape(rows, side, a, b) : { curvature: 0, xOffset: 0 }
            const at = labelAt[i]
            return (
              <React.Fragment key={`${from}-${to}-${i}`}>
                {a && b ? (
                  <AnimatedBeam
                    // A new layout moves the nodes: remount so the beam measures again.
                    key={layoutKey}
                    containerRef={containerRef}
                    fromRef={refs[from]}
                    toRef={refs[to]}
                    curvature={curvature}
                    startXOffset={xOffset}
                    endXOffset={xOffset}
                    reverse={b.x < a.x}
                    delay={i * 0.4}
                    duration={4}
                    pathColor="currentColor"
                    pathOpacity={reduced ? 0.45 : 0.25}
                    gradientStartColor={reduced ? "transparent" : undefined}
                    gradientStopColor={reduced ? "transparent" : undefined}
                    className="text-foreground"
                  />
                ) : null}
                {label ? (
                  <span
                    ref={labelRefs[i]}
                    aria-hidden="true"
                    className="pointer-events-none absolute top-0 left-0 z-20 w-max rounded bg-background px-1 text-center text-xs leading-tight break-words text-muted-foreground"
                    style={{
                      maxWidth: labelMax,
                      transform: at ? `translate(${at.x}px, ${at.y}px)` : undefined,
                      visibility: at ? "visible" : "hidden",
                    }}
                  >
                    {label}
                  </span>
                ) : null}
              </React.Fragment>
            )
          })}
        </div>
      </div>
      <ul className="sr-only">
        {edges.map(([from, to, label], i) => (
          <li key={i}>
            {labels[from] ?? from} → {labels[to] ?? to}
            {label ? `: ${label}` : ""}
          </li>
        ))}
      </ul>
      {caption ? <figcaption className="text-sm text-muted-foreground">{caption}</figcaption> : null}
    </figure>
  )
}
