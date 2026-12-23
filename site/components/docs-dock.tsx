"use client"

import Link from "next/link"
import { usePathname } from "next/navigation"
import {
  Box,
  CircleDashed,
  Hexagon,
  House,
  MessageCircleDashed,
  TriangleDashed,
  type LucideIcon,
} from "lucide-react"

import { cn } from "@/lib/utils"
import { Dock, DockIcon } from "@/components/magicui/dock"

const ICONS: Record<string, LucideIcon> = {
  "/": House,
  "/docs": CircleDashed,
  "/showcase": TriangleDashed,
  "/blog": MessageCircleDashed,
  "/changelog": Box,
  "/faq": Hexagon,
}

/**
 * The bottom navigation of the documentation on a phone.
 *
 * The docs have no footer, and on a small screen the header menu is a
 * reach away; Magic UI's Dock keeps the site's sections under the thumb.
 * The page already leaves room for it (`pb-16` below `sm`).
 */
export function DocsDock({
  items,
  className,
}: {
  items: { href: string; label: string }[]
  className?: string
}) {
  const pathname = usePathname()

  return (
    <nav
      aria-label="Site sections"
      className={cn(
        "pointer-events-none fixed inset-x-0 bottom-0 z-40 flex justify-center pb-[max(0.75rem,env(safe-area-inset-bottom))] sm:hidden",
        className
      )}
    >
      <Dock
        iconSize={36}
        iconMagnification={44}
        className="pointer-events-auto mt-0 h-13 gap-1 border-border bg-background/85 p-1.5 shadow-sm supports-backdrop-filter:bg-background/70"
      >
        {items.map((item) => {
          const Icon = ICONS[item.href] ?? CircleDashed
          const active =
            item.href === "/"
              ? pathname === "/"
              : pathname === item.href || pathname.startsWith(`${item.href}/`)

          return (
            <DockIcon key={item.href} className="p-0!">
              <Link
                href={item.href}
                aria-label={item.label}
                title={item.label}
                aria-current={active ? "page" : undefined}
                className="flex size-9 items-center justify-center rounded-full text-muted-foreground transition-colors outline-none hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring aria-[current=page]:bg-accent aria-[current=page]:text-foreground"
              >
                <Icon className="size-4.5" aria-hidden="true" />
              </Link>
            </DockIcon>
          )
        })}
      </Dock>
    </nav>
  )
}
