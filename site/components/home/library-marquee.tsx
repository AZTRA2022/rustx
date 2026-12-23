import { cn } from "@/lib/utils"
import { Marquee } from "@/components/magicui/marquee"

// The "Measured" table of content/docs/javascript-libraries/compatibility.mdx:
// the packages of apps/hybrid and apps/zoo, which run headless in the native
// engine in CI. Nothing here that the page does not list.
const ROW_ONE = [
  "react",
  "react-dom",
  "tailwindcss",
  "tw-animate-css",
  "esbuild",
  "recharts",
  "react-markdown",
  "lucide-react",
]
const ROW_TWO = [
  "shadcn/ui button",
  "shadcn/ui dialog",
  "shadcn/ui tabs",
  "shadcn/ui card",
  "@radix-ui/react-dialog",
  "@radix-ui/react-tabs",
  "class-variance-authority",
  "clsx",
  "tailwind-merge",
]

function Chip({ name }: { name: string }) {
  return (
    <span className="rounded-lg border border-border bg-surface px-3 py-1.5 font-mono text-xs whitespace-nowrap text-surface-foreground">
      {name}
    </span>
  )
}

/**
 * Two rows of package names, sliding in opposite directions, pausing under
 * the pointer and standing still under reduced motion. The first copy of
 * each row is read; the repeats are hidden by the component.
 */
export function LibraryMarquee({ className }: { className?: string }) {
  return (
    <div
      className={cn(
        "relative flex w-full flex-col overflow-hidden [mask-image:linear-gradient(to_right,transparent,black_12%,black_88%,transparent)]",
        className
      )}
    >
      <Marquee pauseOnHover className="[--duration:35s] [--gap:0.5rem]">
        {ROW_ONE.map((name) => (
          <Chip key={name} name={name} />
        ))}
      </Marquee>
      <Marquee pauseOnHover reverse className="[--duration:40s] [--gap:0.5rem]">
        {ROW_TWO.map((name) => (
          <Chip key={name} name={name} />
        ))}
      </Marquee>
    </div>
  )
}
