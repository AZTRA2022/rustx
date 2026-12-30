"use client"

import * as React from "react"
import { IconMenu3 } from "@tabler/icons-react"
import { cn } from "@/lib/utils"

import { useCanScrollDown } from "@/hooks/use-can-scroll-down"
import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"

function useActiveItem(itemIds: string[]) {
  const [activeId, setActiveId] = React.useState<string | null>(null)

  React.useEffect(() => {
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            setActiveId(entry.target.id)
          }
        }
      },
      { rootMargin: "0% 0% -80% 0%" }
    )

    for (const id of itemIds ?? []) {
      const element = document.getElementById(id)
      if (element) {
        observer.observe(element)
      }
    }

    return () => {
      for (const id of itemIds ?? []) {
        const element = document.getElementById(id)
        if (element) {
          observer.unobserve(element)
        }
      }
    }
  }, [itemIds])

  return activeId
}

export function DocsTableOfContents({
  toc,
  variant = "list",
  className,
}: {
  toc: {
    title?: React.ReactNode
    url: string
    depth: number
  }[]
  variant?: "dropdown" | "list"
  className?: string
}) {
  const [open, setOpen] = React.useState(false)
  const itemIds = React.useMemo(
    () => toc.map((item) => item.url.replace("#", "")),
    [toc]
  )
  const activeHeading = useActiveItem(itemIds)

  if (!toc?.length) {
    return null
  }

  if (variant === "dropdown") {
    return (
      <DropdownMenu open={open} onOpenChange={setOpen}>
        <DropdownMenuTrigger asChild>
          <Button
            variant="outline"
            size="sm"
            className={cn("h-8 md:h-7", className)}
          >
            <IconMenu3 /> On this page
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent
          align="start"
          className="no-scrollbar max-h-[70svh]"
        >
          {toc.map((item) => (
            <DropdownMenuItem
              key={item.url}
              asChild
              onClick={() => {
                setOpen(false)
              }}
              data-depth={item.depth}
              className="data-[depth=3]:pl-6 data-[depth=4]:pl-8"
            >
              <a href={item.url}>{item.title}</a>
            </DropdownMenuItem>
          ))}
        </DropdownMenuContent>
      </DropdownMenu>
    )
  }

  return (
    <div className={cn("flex flex-col pt-0 text-sm", className)}>
      <p className="hud-label mb-3 flex h-6 items-center text-faint">
        On this page
      </p>
      {toc.map((item) => (
        <a
          key={item.url}
          href={item.url}
          className="-ml-px border-l border-border py-1 pl-3 text-[0.8rem] text-muted-foreground no-underline transition-colors hover:text-foreground data-[active=true]:border-foreground data-[active=true]:text-foreground data-[depth=3]:pl-6 data-[depth=4]:pl-9"
          data-active={item.url === `#${activeHeading}`}
          data-depth={item.depth}
        >
          {item.title}
        </a>
      ))}
    </div>
  )
}

/**
 * The scrolling box around a long table of contents. When headings are
 * left below, the bottom of the list fades away; a list that fits is drawn
 * as it is.
 */
export function DocsTocScroll({
  className,
  children,
}: {
  className?: string
  children: React.ReactNode
}) {
  const ref = React.useRef<HTMLDivElement>(null)
  const canScrollDown = useCanScrollDown(ref)

  return (
    <div className="relative flex min-h-0 flex-col">
      <div ref={ref} className={className}>
        {children}
      </div>
      {canScrollDown && (
        // A fade, not Magic UI's ProgressiveBlur: five backdrop-filter layers
        // in a sticky column were blurred again on every scrolled frame of the
        // page, the main cost of scrolling the docs without a GPU.
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-x-0 bottom-0 z-10 h-12 bg-linear-to-b from-transparent to-background"
        />
      )}
    </div>
  )
}
