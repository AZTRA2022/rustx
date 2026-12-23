import { ProgressiveBlur } from "@/components/magicui/progressive-blur"
import { cn } from "@/lib/utils"

/**
 * A blur pinned to the bottom of the viewport while a long list scrolls
 * under it; at the end of the list it rests below the last item, so nothing
 * stays covered. Decorative, and lets the pointer through.
 */
export function ListEndBlur({ className }: { className?: string }) {
  return (
    <div
      aria-hidden="true"
      className={cn(
        "pointer-events-none sticky bottom-0 z-20 h-16 w-full",
        className
      )}
    >
      <ProgressiveBlur height="100%" blurLevels={[0.5, 1, 2, 4, 8, 16]} />
    </div>
  )
}
