import { cn } from "@/lib/utils"

/**
 * A fade pinned to the bottom of the viewport while a long list scrolls
 * under it; at the end of the list it rests below the last item, so nothing
 * stays covered. Decorative, and lets the pointer through.
 *
 * It was Magic UI's ProgressiveBlur: six stacked backdrop-filter layers,
 * each masked, sticky over the whole width. Every scrolled frame blurred the
 * list under it six times over, and without a GPU the page scrolled at a
 * few frames a second. A gradient into the page's background reads the same
 * at the bottom edge and costs nothing to draw.
 */
export function ListEndBlur({ className }: { className?: string }) {
  return (
    <div
      aria-hidden="true"
      className={cn(
        "pointer-events-none sticky bottom-0 z-20 h-16 w-full bg-linear-to-b from-transparent via-background/60 to-background",
        className
      )}
    />
  )
}
