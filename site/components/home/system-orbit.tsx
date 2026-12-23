import {
  BellIcon,
  CameraIcon,
  ClipboardIcon,
  FolderOpenIcon,
  KeyRoundIcon,
  KeyboardIcon,
  MonitorIcon,
  PrinterIcon,
  Volume2Icon,
} from "lucide-react"
import type { ComponentType } from "react"

import { cn } from "@/lib/utils"
import { OrbitingCircles } from "@/components/magicui/orbiting-circles"

type Capability = { name: string; Icon: ComponentType<{ className?: string }> }

// Pages of content/docs/the-system: what rustx-os gives a page.
const INNER: Capability[] = [
  { name: "The clipboard", Icon: ClipboardIcon },
  { name: "File dialogs", Icon: FolderOpenIcon },
  { name: "Notifications and the tray", Icon: BellIcon },
  { name: "Global shortcuts", Icon: KeyboardIcon },
]
const OUTER: Capability[] = [
  { name: "Camera and microphone", Icon: CameraIcon },
  { name: "Printing", Icon: PrinterIcon },
  { name: "Secrets", Icon: KeyRoundIcon },
  { name: "Screens and capture", Icon: MonitorIcon },
  { name: "Sound", Icon: Volume2Icon },
]

function Bubble({ Icon }: Capability) {
  return (
    <span className="flex size-full items-center justify-center rounded-full border border-border bg-background text-foreground shadow-sm">
      <Icon className="size-1/2" />
    </span>
  )
}

/**
 * The system capabilities circling rustx-os. Decoration: the section around
 * it names them, and each one is a page of the documentation. The orbits
 * stand still under reduced motion (the component's own motion-reduce rule).
 */
export function SystemOrbit({ className }: { className?: string }) {
  return (
    <div
      aria-hidden="true"
      className={cn(
        "relative flex h-[19rem] w-full items-center justify-center overflow-hidden md:h-[23rem]",
        className
      )}
    >
      <span className="z-10 rounded-full border border-orange-500/40 bg-background px-4 py-2 font-mono text-sm font-medium shadow-sm">
        rustx-os
      </span>
      <OrbitingCircles iconSize={38} radius={80} duration={24}>
        {INNER.map((c) => (
          <Bubble key={c.name} {...c} />
        ))}
      </OrbitingCircles>
      <OrbitingCircles iconSize={44} radius={135} duration={36} reverse>
        {OUTER.map((c) => (
          <Bubble key={c.name} {...c} />
        ))}
      </OrbitingCircles>
    </div>
  )
}
