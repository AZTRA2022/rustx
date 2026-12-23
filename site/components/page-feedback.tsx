"use client"

import * as React from "react"
import { IconEdit, IconThumbDown, IconThumbUp } from "@tabler/icons-react"

import { docsEditUrl, docsFeedbackUrl } from "@/lib/giscus"
import { cn } from "@/lib/utils"

const KEY = "rustx-docs-helpful:"

const BUTTON =
  "inline-flex h-8 items-center gap-1.5 rounded-md border bg-background px-3 text-sm font-medium outline-none hover:bg-accent hover:text-accent-foreground focus-visible:ring-2 focus-visible:ring-ring motion-safe:transition-colors [&_svg]:size-4 [&_svg]:shrink-0"

/**
 * "Was this page helpful?" at the end of a docs page, and the link that
 * edits the page on GitHub. A yes is remembered per page in localStorage;
 * a no opens a feedback discussion with the page filled in.
 */
export function PageFeedback({
  title,
  url,
  path,
  className,
}: {
  /** The page's title. */
  title: string
  /** The page's absolute URL. */
  url: string
  /** The page's file under content/docs, e.g. `async/index.mdx`. */
  path: string
  className?: string
}) {
  const [thanked, setThanked] = React.useState(false)

  React.useEffect(() => {
    try {
      setThanked(localStorage.getItem(KEY + url) === "yes")
    } catch {
      // Storage can be blocked; the question is asked again.
    }
  }, [url])

  function yes() {
    setThanked(true)
    try {
      localStorage.setItem(KEY + url, "yes")
    } catch {
      // Nothing to remember it in.
    }
  }

  return (
    <div
      className={cn(
        "flex flex-col gap-3 border-t pt-6 sm:flex-row sm:items-center sm:justify-between",
        className
      )}
    >
      <div
        role="group"
        aria-label="Was this page helpful?"
        className="flex flex-wrap items-center gap-2"
      >
        {thanked ? (
          <p role="status" className="text-sm font-medium">
            Thanks!
          </p>
        ) : (
          <>
            <span className="text-sm text-muted-foreground">
              Was this page helpful?
            </span>
            <button type="button" onClick={yes} className={BUTTON}>
              <IconThumbUp aria-hidden="true" />
              Yes
            </button>
            <a
              href={docsFeedbackUrl(title, url)}
              target="_blank"
              rel="noopener noreferrer"
              className={BUTTON}
            >
              <IconThumbDown aria-hidden="true" />
              No
              <span className="sr-only">
                (opens a GitHub Discussion in a new tab)
              </span>
            </a>
          </>
        )}
      </div>
      <a
        href={docsEditUrl(path)}
        target="_blank"
        rel="noopener noreferrer"
        className="inline-flex items-center gap-1.5 rounded-sm text-sm text-muted-foreground underline-offset-4 outline-none hover:text-foreground hover:underline focus-visible:ring-2 focus-visible:ring-ring [&_svg]:size-4"
      >
        <IconEdit aria-hidden="true" />
        Edit this page on GitHub
        <span className="sr-only">(opens in a new tab)</span>
      </a>
    </div>
  )
}
