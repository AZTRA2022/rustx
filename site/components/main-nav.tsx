"use client"

import Link from "next/link"
import { usePathname } from "next/navigation"

import { cn } from "@/lib/utils"
import Image from "next/image"
import logo from '@/assets/icon.webp'

export function MainNav({
  items,
  className,
  ...props
}: React.ComponentProps<"nav"> & {
  items: { href: string; label: string }[]
}) {
  const pathname = usePathname()

  return (
    <nav className={cn("h-full items-stretch", className)} {...props}>
      <Link
        href="/"
        className="flex items-center gap-2.5 border-r border-border pr-5 hover:opacity-70"
      >
        <Image alt="" src={logo} height={24} width={24} />
        <span className="font-display text-[15px] tracking-[-0.02em]">rustx</span>
      </Link>
      <ul className="flex h-full items-stretch pl-2">
        {items.map((item) => {
          const active =
            item.href === "/" ? pathname === "/" : pathname.startsWith(item.href)
          return (
            <li key={item.href} className="flex items-stretch">
              <Link
                href={item.href}
                data-active={active}
                className="group flex h-full items-center px-1.5 hud-label whitespace-nowrap text-muted-foreground hover:text-foreground data-[active=true]:text-foreground"
              >
                <span className="px-1.5 py-0.5 group-hover:bg-invert group-hover:text-invert-foreground group-data-[active=true]:bg-invert group-data-[active=true]:text-invert-foreground">
                  {item.label}
                </span>
              </Link>
            </li>
          )
        })}
      </ul>
    </nav>
  )
}
