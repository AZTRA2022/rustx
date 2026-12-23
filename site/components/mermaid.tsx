"use client"

// A diagram written in Mermaid's text, drawn in the browser.
// https://mermaid.js.org/intro/syntax-reference.html
import * as React from "react"

export function Mermaid({ chart, caption }: { chart: string; caption?: string }) {
  const id = React.useId().replace(/:/g, "")
  const [svg, setSvg] = React.useState<string>("")
  const [failed, setFailed] = React.useState<string>("")

  React.useEffect(() => {
    let live = true
    import("mermaid")
      .then(async ({ default: mermaid }) => {
        const dark = document.documentElement.classList.contains("dark")
        mermaid.initialize({ startOnLoad: false, theme: dark ? "dark" : "neutral", securityLevel: "strict" })
        const { svg } = await mermaid.render(`mermaid-${id}`, chart.trim())
        if (live) setSvg(svg)
      })
      .catch((error: unknown) => live && setFailed(String(error)))
    return () => {
      live = false
    }
  }, [chart, id])

  return (
    <figure className="my-6 flex flex-col items-center gap-2">
      {failed ? (
        <pre className="w-full overflow-x-auto text-sm">{chart}</pre>
      ) : (
        <div className="w-full overflow-x-auto [&_svg]:mx-auto" dangerouslySetInnerHTML={{ __html: svg }} />
      )}
      {caption ? <figcaption className="text-muted-foreground text-sm">{caption}</figcaption> : null}
    </figure>
  )
}
