"use client"

import * as React from "react"
import { useTheme } from "next-themes"

import { cn } from "@/lib/utils"
import { useMetaColor } from "@/hooks/use-meta-color"
import { AnimatedThemeToggler } from "@/components/magicui/animated-theme-toggler"
import { buttonVariants, type Button } from "@/components/ui/button"

const subscribe = () => () => {}

/**
 * The theme switch: Magic UI's AnimatedThemeToggler, driven by
 * next-themes. It reveals the new theme from the button (a view
 * transition, skipped when motion is reduced), and next-themes keeps
 * the choice; "Follow the system" stays in the ⌘K menu.
 */
export function ModeSwitcher({
  variant = "ghost",
  className,
}: {
  variant?: React.ComponentProps<typeof Button>["variant"]
  className?: React.ComponentProps<typeof Button>["className"]
}) {
  const { setTheme, resolvedTheme } = useTheme()
  const { setMetaColor, metaColor } = useMetaColor()
  // The server does not know the theme: draw "light" until hydrated, so
  // the first client render matches the HTML.
  const mounted = React.useSyncExternalStore(
    subscribe,
    () => true,
    () => false
  )

  React.useEffect(() => {
    setMetaColor(metaColor)
  }, [metaColor, setMetaColor])

  const onThemeChange = React.useCallback(
    (theme: "light" | "dark") => setTheme(theme),
    [setTheme]
  )

  return (
    <AnimatedThemeToggler
      theme={mounted && resolvedTheme === "dark" ? "dark" : "light"}
      onThemeChange={onThemeChange}
      aria-label="Change theme"
      className={cn(
        buttonVariants({ variant, size: "icon" }),
        "group/toggle extend-touch-target size-8 [&_svg]:size-4.5!",
        className
      )}
    />
  )
}
