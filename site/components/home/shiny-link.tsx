"use client"

import Link from "next/link"
import { motion, useReducedMotion, type MotionProps } from "motion/react"
import { useRef, type ComponentProps } from "react"

import { cn } from "@/lib/utils"
import { useActive } from "@/components/magicui/in-view"

// Magic UI's ShinyButton renders a <button>; this is the same markup and the
// same motion on a next/link, so it can lead to a page. Under reduced motion
// the shine stays parked where the text is fully visible, as in the original.

const MotionLink = motion.create(Link)

const animation: MotionProps = {
  initial: { "--x": "100%", scale: 0.8 },
  animate: { "--x": "-100%", scale: 1 },
  whileTap: { scale: 0.95 },
  transition: {
    repeat: Infinity,
    repeatType: "loop",
    repeatDelay: 1,
    type: "spring",
    stiffness: 20,
    damping: 15,
    mass: 2,
    scale: { type: "spring", stiffness: 200, damping: 5, mass: 0.5 },
  },
}

const still: MotionProps = {
  ...animation,
  animate: { "--x": "100%", scale: 1 },
  transition: { duration: 0 },
}

export function ShinyLink({
  href,
  children,
  className,
}: {
  href: ComponentProps<typeof Link>["href"]
  children: string
  className?: string
}) {
  const reduceMotion = useReducedMotion()
  // The shine is an endless spring run by script, which repaints a mask on
  // every frame: it moves only while the link can be seen.
  const ref = useRef<HTMLAnchorElement>(null)
  const active = useActive(ref, "100px")

  return (
    <MotionLink
      ref={ref}
      href={href}
      className={cn(
        "relative inline-flex cursor-pointer items-center rounded-lg border border-border px-6 py-2 font-medium bg-background/80 transition-shadow duration-300 ease-in-out hover:shadow dark:bg-[radial-gradient(circle_at_50%_0%,color-mix(in_oklch,var(--primary)_10%,transparent)_0%,transparent_60%)]",
        "focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background focus-visible:outline-none",
        className
      )}
      {...(reduceMotion || !active ? still : animation)}
    >
      <span
        className="relative block size-full text-sm tracking-wide text-foreground/80 uppercase dark:font-light dark:text-foreground/90"
        style={{
          maskImage:
            "linear-gradient(-75deg,var(--primary) calc(var(--x) + 20%),transparent calc(var(--x) + 30%),var(--primary) calc(var(--x) + 100%))",
        }}
      >
        {children}
      </span>
      <span
        aria-hidden="true"
        style={{
          mask: "linear-gradient(rgb(0,0,0), rgb(0,0,0)) content-box exclude,linear-gradient(rgb(0,0,0), rgb(0,0,0))",
          WebkitMask:
            "linear-gradient(rgb(0,0,0), rgb(0,0,0)) content-box exclude,linear-gradient(rgb(0,0,0), rgb(0,0,0))",
          backgroundImage:
            "linear-gradient(-75deg,color-mix(in oklch,var(--primary) 10%,transparent) calc(var(--x) + 20%),color-mix(in oklch,var(--primary) 50%,transparent) calc(var(--x) + 25%),color-mix(in oklch,var(--primary) 10%,transparent) calc(var(--x) + 100%))",
        }}
        className="absolute inset-0 z-10 block rounded-[inherit] p-px"
      />
    </MotionLink>
  )
}
