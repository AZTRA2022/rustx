"use client"

import * as React from "react"
import Giscus from "@giscus/react"
import { IconBrandGithub, IconChevronDown, IconMessageCircle } from "@tabler/icons-react"
import { useTheme } from "next-themes"

import { GISCUS } from "@/lib/giscus"
import { cn } from "@/lib/utils"

/**
 * Mounts its children only once the box comes near the viewport, so a page
 * loads no giscus iframe until the reader scrolls to it.
 */
function WhenNear({ children }: { children: React.ReactNode }) {
  const ref = React.useRef<HTMLDivElement>(null)
  const [near, setNear] = React.useState(false)

  React.useEffect(() => {
    const node = ref.current
    if (!node || near) return
    if (typeof IntersectionObserver === "undefined") {
      setNear(true)
      return
    }
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          setNear(true)
          observer.disconnect()
        }
      },
      { rootMargin: "600px 0px" }
    )
    observer.observe(node)
    return () => observer.disconnect()
  }, [near])

  return (
    <div ref={ref} className="min-h-40">
      {near ? (
        children
      ) : (
        <div
          aria-hidden="true"
          className="h-40 rounded-lg bg-muted/50 motion-safe:animate-pulse"
        />
      )}
    </div>
  )
}

/** The giscus thread itself, in the site's light or dark. */
function Thread({ term }: { term: string }) {
  const { resolvedTheme } = useTheme()

  return (
    <Giscus
      repo={GISCUS.repo}
      repoId={GISCUS.repoId}
      category={GISCUS.category}
      categoryId={GISCUS.categoryId}
      mapping="specific"
      term={term}
      strict="1"
      reactionsEnabled="1"
      emitMetadata="0"
      inputPosition="top"
      theme={resolvedTheme === "dark" ? "noborder_dark" : "noborder_light"}
      lang="en"
      loading="lazy"
    />
  )
}

export interface CommentsProps {
  /** The discussion this block shows, e.g. `blog/<slug>`. */
  term: string
  /** Hide the thread behind a button that says this. */
  collapsible?: string
  /** With `collapsible`, start open. */
  defaultOpen?: boolean
  /** The level of the "Comments" heading. */
  headingLevel?: 2 | 3
  className?: string
}

/**
 * Comments and reactions from GitHub Discussions, through giscus. Renders
 * nothing when no category id is configured.
 */
export function Comments({
  term,
  collapsible,
  defaultOpen = false,
  headingLevel = 2,
  className,
}: CommentsProps) {
  const id = React.useId()
  const [open, setOpen] = React.useState(!collapsible || defaultOpen)

  if (!GISCUS.categoryId) return null

  const Heading = headingLevel === 2 ? "h2" : "h3"
  const panelId = `${id}-comments`
  const headingId = `${id}-heading`

  const body = (
    <div className="flex flex-col gap-4">
      <div className="flex flex-col gap-1">
        <Heading
          id={headingId}
          className="flex items-center gap-2 text-lg font-semibold tracking-tight"
        >
          <IconMessageCircle aria-hidden="true" className="size-5" />
          Comments
        </Heading>
        <p className="flex items-center gap-1.5 text-sm text-muted-foreground">
          <IconBrandGithub aria-hidden="true" className="size-4 shrink-0" />
          Sign in with GitHub to comment or react.
        </p>
      </div>
      <WhenNear>
        <Thread term={term} />
      </WhenNear>
    </div>
  )

  return (
    <section
      aria-labelledby={open ? headingId : undefined}
      aria-label={open ? undefined : collapsible}
      className={cn(
        "rounded-xl border bg-card/60 text-card-foreground",
        open ? "p-4 sm:p-6" : "p-0",
        className
      )}
    >
      {collapsible ? (
        <button
          type="button"
          aria-expanded={open}
          aria-controls={panelId}
          onClick={() => setOpen((value) => !value)}
          className={cn(
            "flex w-full items-center justify-between gap-2 rounded-lg text-left text-sm font-medium outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring",
            open ? "mb-4 text-muted-foreground" : "px-4 py-3 sm:px-6"
          )}
        >
          <span className="flex items-center gap-2">
            <IconMessageCircle aria-hidden="true" className="size-4" />
            {collapsible}
          </span>
          <IconChevronDown
            aria-hidden="true"
            className={cn(
              "size-4 shrink-0 motion-safe:transition-transform",
              open && "rotate-180"
            )}
          />
        </button>
      ) : null}
      <div id={panelId} hidden={!open}>
        {open ? body : null}
      </div>
    </section>
  )
}
