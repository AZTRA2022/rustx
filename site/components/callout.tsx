import { cn } from "@/lib/utils"

import {
  Alert,
  AlertDescription,
  AlertTitle,
} from "@/components/ui/alert"
import { ShineBorder } from "@/components/magicui/shine-border"

/** The colours the border shines in, per variant. */
const shineColors: Record<"default" | "info" | "warning", string[]> = {
  default: ["#A07CFE", "#FE8FB5", "#FFBE7B"],
  info: ["#38BDF8", "#818CF8", "#22D3EE"],
  warning: ["#F59E0B", "#F97316", "#FACC15"],
}

function calloutVariant(type?: string): "default" | "info" | "warning" {
  if (type === "warn" || type === "warning") return "warning"
  if (type === "info") return "info"
  return "default"
}

export function Callout({
  title,
  children,
  icon,
  className,
  variant: variantProp,
  type,
  ...props
}: React.ComponentProps<typeof Alert> & {
  icon?: React.ReactNode
  variant?: "default" | "info" | "warning"
  /** Alias of `variant`, as MDX content writes it: warn/warning, info, else default. */
  type?: string
}) {
  const variant = variantProp ?? calloutVariant(type)
  return (
    <Alert
      data-variant={variant}
      className={cn(
        // minmax(0, 1fr), not 1fr: a 1fr track is at least as wide as its
        // widest line, so a code block inside pushed the callout out of the
        // page instead of scrolling. Only inline code gets the border; a
        // block's <code> is the whole block.
        "not-typeset mt-6 w-auto grid-cols-[0_minmax(0,1fr)] rounded-2xl border-surface bg-surface text-surface-foreground has-[>svg]:grid-cols-[calc(var(--spacing)*4)_minmax(0,1fr)] md:-mx-1 **:[a]:font-medium **:[a]:underline **:[a]:decoration-current/30 **:[a]:hover:decoration-current **:[:not(pre)>code]:border",
        className
      )}
      {...props}
    >
      <ShineBorder aria-hidden="true" shineColor={shineColors[variant]} />
      {icon}
      {title && <AlertTitle>{title}</AlertTitle>}
      <AlertDescription className="min-w-0 text-card-foreground/80 *:[figure]:w-full *:[figure]:min-w-0">
        {children}
      </AlertDescription>
    </Alert>
  )
}
