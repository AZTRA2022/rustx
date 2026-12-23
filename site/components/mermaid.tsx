"use client"

// A diagram written in Mermaid's text, drawn in the browser.
// https://mermaid.js.org/intro/syntax-reference.html
//
// It never scrolls: the SVG is scaled to the width of the column (aspect kept).
// So that a scaled diagram stays readable, the diagram is laid out for the width
// it is given: sequence messages wrap, and a narrow column (a phone) gets
// tighter actors and a smaller chart.
//
// The mermaid library (large) is fetched only once a diagram comes within a
// screen of the viewport; until then the figure keeps a placeholder height.
import * as React from "react"

import { cn } from "@/lib/utils"
import { observeInView } from "@/components/magicui/in-view"

const NARROW_BELOW = 560

/** Per-diagram config, sent as an init directive (so diagrams never race on a global). */
function config(narrow: boolean) {
  return {
    flowchart: { useMaxWidth: true, wrappingWidth: narrow ? 150 : 200 },
    state: { useMaxWidth: true },
    sequence: {
      useMaxWidth: true,
      wrap: true,
      width: narrow ? 96 : 140,
      actorMargin: narrow ? 16 : 40,
      boxMargin: 8,
      diagramMarginX: 8,
      diagramMarginY: 8,
      noteMargin: 8,
      messageMargin: narrow ? 30 : 36,
      actorFontSize: narrow ? 13 : 14,
      messageFontSize: narrow ? 13 : 14,
      noteFontSize: narrow ? 12 : 13,
    },
    xyChart: { useMaxWidth: true, width: narrow ? 360 : 700, height: narrow ? 300 : 400 },
  }
}

export function Mermaid({ chart, caption }: { chart: string; caption?: string }) {
  const id = React.useId().replace(/:/g, "")
  const ref = React.useRef<HTMLDivElement>(null)
  const [narrow, setNarrow] = React.useState<boolean | null>(null)
  const [svg, setSvg] = React.useState<string>("")
  const [failed, setFailed] = React.useState<string>("")
  const [near, setNear] = React.useState(false)

  React.useEffect(() => {
    const el = ref.current
    if (!el) return
    const observer = new ResizeObserver(([entry]) => setNarrow(entry.contentRect.width < NARROW_BELOW))
    observer.observe(el)
    // Once near, it stays drawn: the observer only has to say it once.
    const stop = observeInView(el, (inView) => inView && setNear(true), "100% 0px")
    return () => {
      observer.disconnect()
      stop()
    }
  }, [])

  React.useEffect(() => {
    if (narrow === null || !near) return
    let live = true
    import("mermaid")
      .then(async ({ default: mermaid }) => {
        const dark = document.documentElement.classList.contains("dark")
        mermaid.initialize({ startOnLoad: false, theme: dark ? "dark" : "neutral", securityLevel: "strict" })
        const text = chart.trim()
        // A chart with its own front matter or directive keeps it.
        const source = /^(---|%%\{)/.test(text) ? text : `%%{init: ${JSON.stringify(config(narrow))}}%%\n${text}`
        const { svg } = await mermaid.render(`mermaid-${id}`, source)
        if (live) setSvg(svg)
      })
      .catch((error: unknown) => live && setFailed(String(error)))
    return () => {
      live = false
    }
  }, [chart, id, narrow, near])

  return (
    <figure className="my-6 flex flex-col items-center gap-2">
      {failed ? (
        <pre className="w-full text-sm break-words whitespace-pre-wrap">{chart}</pre>
      ) : (
        <div
          ref={ref}
          className={cn(
            "w-full overflow-x-clip [&_svg]:mx-auto [&_svg]:block [&_svg]:h-auto [&_svg]:max-w-full",
            // Room for the diagram before it is drawn, so the page does not jump as much.
            !svg && "min-h-32"
          )}
          dangerouslySetInnerHTML={{ __html: svg }}
        />
      )}
      {caption ? <figcaption className="text-muted-foreground text-sm">{caption}</figcaption> : null}
    </figure>
  )
}
