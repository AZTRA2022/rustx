"use client"

import { useReducedMotion } from "motion/react"

import { cn } from "@/lib/utils"
import {
  AnimatedSpan,
  Terminal,
  TypingAnimation,
} from "@/components/magicui/terminal"

/**
 * The install commands typed one after the other. Screen readers get the
 * whole text at once, and reduced motion shows it without typing.
 */
export function InstallTerminal({
  commands,
  className,
}: {
  commands: string
  className?: string
}) {
  const reduceMotion = useReducedMotion()
  const lines = commands.split("\n")

  return (
    <div className={cn("relative", className)}>
      <pre className="sr-only">{commands}</pre>
      <div aria-hidden="true">
        {reduceMotion ? (
          <Terminal sequence={false} className="max-w-none font-mono">
            {lines.map((line, i) => (
              <span key={i} className="min-h-5 text-sm">
                {line ? `$ ${line}` : ""}
              </span>
            ))}
          </Terminal>
        ) : (
          <Terminal className="max-w-none font-mono">
            {lines.map((line, i) =>
              line ? (
                <TypingAnimation key={i} duration={35} className="min-h-5">
                  {`$ ${line}`}
                </TypingAnimation>
              ) : (
                <AnimatedSpan key={i} className="min-h-5">
                  {" "}
                </AnimatedSpan>
              )
            )}
          </Terminal>
        )}
      </div>
    </div>
  )
}
