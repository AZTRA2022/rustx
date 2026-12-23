"use client"

import { useState } from "react"
import dynamic from "next/dynamic"

import { SpinningText } from "@/components/magicui/spinning-text"
import { Button } from "@/components/ui/button"

const ConfettiButton = dynamic(
  () => import("@/components/magicui/confetti").then((m) => m.ConfettiButton),
  {
    ssr: false,
    loading: () => (
      <Button variant="outline" size="sm" disabled>
        Copy version
      </Button>
    ),
  }
)

/** The badge that turns beside the newest release. */
export function LatestBadge() {
  return (
    <SpinningText
      duration={16}
      radius={5.2}
      className="size-16 shrink-0 font-mono text-[9px] tracking-wider text-muted-foreground uppercase"
    >
      {"latest release • "}
    </SpinningText>
  )
}

/**
 * Copies the newest version to the clipboard, and celebrates it once per
 * click: the confetti starts from the button, never on load, and stays
 * still for anyone who asked for reduced motion.
 */
export function CopyVersion({ version }: { version: string }) {
  const [copied, setCopied] = useState(false)

  return (
    <div className="flex items-center gap-3">
      <ConfettiButton
        variant="outline"
        size="sm"
        options={{
          particleCount: 90,
          spread: 70,
          startVelocity: 35,
          disableForReducedMotion: true,
        }}
        onClick={() => {
          void navigator.clipboard?.writeText(version).then(
            () => setCopied(true),
            () => setCopied(false)
          )
        }}
      >
        Copy version
      </ConfettiButton>
      <span
        aria-live="polite"
        className="font-mono text-xs text-muted-foreground"
      >
        {copied ? `Copied ${version}` : null}
      </span>
    </div>
  )
}
