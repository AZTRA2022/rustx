import Link from "next/link"
import { ArrowRight } from "lucide-react"

import { cn } from "@/lib/utils"

/**
 * A section of the home page drawn as a sheet: a framed column with a
 * section bar (its number and name in small capitals, a crosshair at each
 * top corner), then its heading.
 */
export function SheetSection({
  index,
  label,
  aside,
  heading,
  children,
}: {
  index: string
  label: string
  aside?: React.ReactNode
  heading?: React.ReactNode
  children: React.ReactNode
}) {
  return (
    <section id={`section-${index}`} className="relative scroll-mt-(--header-height) border-t border-border">
      <div className="relative mx-auto max-w-[1280px] border-x border-border">
        <span aria-hidden className="tick -top-[6px] -left-[6px] z-10" />
        <span aria-hidden className="tick -top-[6px] -right-[6px] z-10" />
        <div className="flex items-center justify-between gap-4 border-b border-border px-6 py-3 md:px-10">
          <p className="hud-label text-muted-foreground">
            <span className="text-faint">{index}</span>
            <span className="mx-2 text-faint">/</span>
            {label}
          </p>
          {aside && <div className="hud-label hidden text-faint sm:block">{aside}</div>}
        </div>
        {heading && <div className="border-b border-border px-6 py-10 md:px-10 md:py-14">{heading}</div>}
        {children}
      </div>
    </section>
  )
}

/** Cells laid edge to edge, the hairlines between them drawn by the gap. */
export function SheetGrid({
  className,
  children,
}: {
  className?: string
  children: React.ReactNode
}) {
  return (
    <div className={cn("grid gap-px bg-border md:grid-cols-2 lg:grid-cols-3", className)}>
      {children}
    </div>
  )
}

/**
 * One cell: a strip with its number and kind, a figure on the sunken
 * ground, the title and the text, and the way on to the documentation.
 */
export function SheetCell({
  index,
  kind,
  title,
  children,
  figure,
  figureClassName,
  href,
  cta,
  className,
}: {
  index: string
  kind: string
  title: string
  children: React.ReactNode
  figure?: React.ReactNode
  figureClassName?: string
  href?: string
  cta?: string
  className?: string
}) {
  return (
    <article className={cn("group flex flex-col bg-background", className)}>
      <div className="flex items-center justify-between gap-4 border-b border-border px-6 py-2.5">
        <p className="hud-label text-muted-foreground">{kind}</p>
        <p className="hud-label text-faint tabular-nums">{index}</p>
      </div>
      {figure && (
        <div
          className={cn(
            "relative h-56 overflow-hidden border-b border-border bg-sunken",
            figureClassName
          )}
        >
          {figure}
        </div>
      )}
      <div className="flex flex-1 flex-col gap-3 px-6 py-6">
        <h3 className="font-display text-xl tracking-[-0.02em]">{title}</h3>
        <p className="text-sm leading-relaxed text-muted-foreground">{children}</p>
      </div>
      {href && cta && (
        <Link
          href={href}
          className="invert-block hud-label flex items-center justify-between gap-3 border-t border-border px-6 py-3 text-muted-foreground"
        >
          {cta}
          <ArrowRight aria-hidden className="size-3.5 transition-transform group-hover:translate-x-0.5 motion-reduce:transition-none" />
        </Link>
      )}
    </article>
  )
}
