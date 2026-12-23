import Link from "next/link"
import { ArrowRight } from "lucide-react"
import type { ComponentProps, CSSProperties } from "react"

import { cn } from "@/lib/utils"

// Magic UI's ShimmerButton and InteractiveHoverButton render a <button>, and
// a <button> inside an <a> is invalid HTML. These are the same markup on a
// next/link, so the call to action stays a real link.

type LinkProps = ComponentProps<typeof Link>

export function ShimmerLink({ className, children, style, ...props }: LinkProps) {
  return (
    <Link
      style={
        {
          "--spread": "90deg",
          "--shimmer-color": "#ffffff",
          "--radius": "100px",
          "--speed": "3s",
          "--cut": "0.05em",
          "--bg": "#0a0a0a",
          ...style,
        } as CSSProperties
      }
      className={cn(
        "group relative z-0 inline-flex cursor-pointer items-center justify-center overflow-hidden [border-radius:var(--radius)] border border-white/10 px-6 py-2.5 text-sm font-medium whitespace-nowrap text-white [background:var(--bg)] dark:border-white/20",
        "transform-gpu transition-transform duration-300 ease-in-out active:translate-y-px motion-reduce:transition-none",
        "focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background focus-visible:outline-none",
        className
      )}
      {...props}
    >
      <span
        aria-hidden="true"
        className="@container-[size] absolute inset-0 -z-30 overflow-visible blur-[2px] motion-reduce:hidden"
      >
        <span className="animate-shimmer-slide absolute inset-0 aspect-[1] h-[100cqh] rounded-none [mask:none]">
          <span className="animate-spin-around absolute -inset-full w-auto [translate:0_0] rotate-0 [background:conic-gradient(from_calc(270deg-(var(--spread)*0.5)),transparent_0,var(--shimmer-color)_var(--spread),transparent_var(--spread))]" />
        </span>
      </span>
      {children}
      <span
        aria-hidden="true"
        className="absolute inset-0 size-full rounded-2xl shadow-[inset_0_-8px_10px_#ffffff1f] transition-all duration-300 ease-in-out group-hover:shadow-[inset_0_-6px_10px_#ffffff3f] group-active:shadow-[inset_0_-10px_10px_#ffffff3f]"
      />
      <span
        aria-hidden="true"
        className="absolute inset-(--cut) -z-20 [border-radius:var(--radius)] [background:var(--bg)]"
      />
    </Link>
  )
}

export function HoverLink({ className, children, ...props }: LinkProps) {
  return (
    <Link
      className={cn(
        "group relative inline-flex w-auto cursor-pointer overflow-hidden rounded-full border border-border bg-background px-6 py-2.5 text-center text-sm font-medium text-foreground",
        "focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background focus-visible:outline-none",
        className
      )}
      {...props}
    >
      <span className="flex items-center justify-center gap-2">
        <span
          aria-hidden="true"
          className="size-2 shrink-0 rounded-full bg-primary transition-all duration-300 group-hover:scale-[100.8] group-focus-visible:scale-[100.8] motion-reduce:transition-none"
        />
        <span className="inline-block transition-all duration-300 group-hover:translate-x-12 group-hover:opacity-0 group-focus-visible:translate-x-12 group-focus-visible:opacity-0 motion-reduce:transition-none">
          {children}
        </span>
      </span>
      <span
        aria-hidden="true"
        className="absolute inset-0 z-10 flex translate-x-12 items-center justify-center gap-2 text-primary-foreground opacity-0 transition-all duration-300 group-hover:translate-x-0 group-hover:opacity-100 group-focus-visible:translate-x-0 group-focus-visible:opacity-100 motion-reduce:transition-none"
      >
        <span>{children}</span>
        <ArrowRight className="size-4" />
      </span>
    </Link>
  )
}

// Magic UI's PulsatingButton is a <button> too. Its keyframes in globals.css
// are written with `boxShadow:` (a JavaScript name, which CSS ignores), so
// this link carries its own, scoped by name; the ring is the brand orange and
// stops under reduced motion.
const PULSE_KEYFRAMES = `@keyframes home-pulsating-link {
  0%, 100% { box-shadow: 0 0 0 0 var(--pulse-color); }
  50% { box-shadow: 0 0 0 var(--distance) var(--pulse-color); }
}`

export function PulsatingLink({
  className,
  children,
  style,
  ...props
}: LinkProps) {
  return (
    <Link
      style={
        {
          "--pulse-color": "color-mix(in oklch, #f97316 45%, transparent)",
          "--distance": "10px",
          ...style,
        } as CSSProperties
      }
      className={cn(
        "relative inline-flex cursor-pointer items-center justify-center gap-2 rounded-full bg-primary px-6 py-2.5 text-center text-sm font-medium text-primary-foreground",
        "focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background focus-visible:outline-none",
        className
      )}
      {...props}
    >
      <style href="home-pulsating-link" precedence="default">
        {PULSE_KEYFRAMES}
      </style>
      <span className="relative z-10 flex items-center gap-2">
        {children}
        <ArrowRight aria-hidden="true" className="size-4" />
      </span>
      <span
        aria-hidden="true"
        className="pointer-events-none absolute inset-0 animate-[home-pulsating-link_1.6s_ease-out_infinite] rounded-[inherit] motion-reduce:animate-none"
      />
    </Link>
  )
}
