"use client"

import { IconCheck, IconCopy } from "@tabler/icons-react"

import { cn } from "@/lib/utils"
import { useCopyToClipboard } from "@/hooks/use-copy-to-clipboard"
import { CopyParticles } from "@/components/copy-particles"
import { RippleButton } from "@/components/magicui/ripple-button"
import { buttonVariants } from "@/components/ui/button"

/**
 * “Copy page”.
 *
 * shadcn opens a menu here to v0, ChatGPT and Claude; we keep the
 * only thing that belongs to no one: the text of the page, as
 * it is written.
 *
 * A press sends a wave across the button (Magic UI's RippleButton: a
 * CSS ripple, so no page holds a WebGL context for one button) and a
 * few particles (CoolMode); both stay still with reduced motion.
 */
export function DocsCopyPage({ page }: { page: string; url?: string }) {
  const { copyToClipboard, isCopied } = useCopyToClipboard()

  return (
    <CopyParticles>
      <RippleButton
        rippleColor="var(--muted-foreground)"
        className={cn(
          buttonVariants({ variant: "secondary", size: "sm" }),
          "h-8 cursor-pointer border-0 shadow-none md:h-7 [&>div]:flex [&>div]:items-center [&>div]:gap-1.5"
        )}
        onClick={() => copyToClipboard(page)}
      >
        {isCopied ? (
          <IconCheck className="size-3.5" />
        ) : (
          <IconCopy className="size-3.5" />
        )}
        {isCopied ? "Copied" : "Copy page"}
      </RippleButton>
    </CopyParticles>
  )
}
