"use client"

import dynamic from "next/dynamic"
import { useRef } from "react"
import { useInView } from "motion/react"
import {
  IconBrandApple,
  IconBrandDebian,
  IconBrandGithub,
  IconBrandJavascript,
  IconBrandNodejs,
  IconBrandNpm,
  IconBrandRadixUi,
  IconBrandReact,
  IconBrandRust,
  IconBrandTailwind,
  IconBrandTypescript,
  IconBrandUbuntu,
  IconBrandVscode,
  IconBrandWindows,
} from "@tabler/icons-react"

const IconCloud = dynamic(
  () => import("@/components/magicui/icon-cloud").then((m) => m.IconCloud),
  { ssr: false }
)

// Only what the documentation says rustx is written in, runs, builds with or
// is tested on. The cloud draws each mark into a canvas from an SVG data URL,
// where currentColor is lost, so each has a colour that reads on both themes.
//  - Rust, npm, Node.js: getting-started/installation.mdx
//  - React, Tailwind CSS, Radix: javascript-libraries/compatibility.mdx
//  - TypeScript, JavaScript: javascript-libraries/your-own-components.mdx
//  - Windows, macOS, Debian and Ubuntu (Linux): getting-started/installation.mdx
//  - VS Code: tooling/the-editor.mdx; GitHub (the CI runners): the-system/platforms.mdx
export const TECHNOLOGIES = [
  { name: "Rust", Icon: IconBrandRust, color: "#ce412b" },
  { name: "React", Icon: IconBrandReact, color: "#149eca" },
  { name: "TypeScript", Icon: IconBrandTypescript, color: "#3178c6" },
  { name: "JavaScript", Icon: IconBrandJavascript, color: "#d4a20b" },
  { name: "Tailwind CSS", Icon: IconBrandTailwind, color: "#0ea5e9" },
  { name: "Radix", Icon: IconBrandRadixUi, color: "#8b8b93" },
  { name: "npm", Icon: IconBrandNpm, color: "#cb3837" },
  { name: "Node.js", Icon: IconBrandNodejs, color: "#5fa04e" },
  { name: "Linux (Debian)", Icon: IconBrandDebian, color: "#d70a53" },
  { name: "Linux (Ubuntu)", Icon: IconBrandUbuntu, color: "#e95420" },
  { name: "Windows", Icon: IconBrandWindows, color: "#0078d4" },
  { name: "macOS", Icon: IconBrandApple, color: "#8b8b93" },
  { name: "VS Code", Icon: IconBrandVscode, color: "#0a84d6" },
  { name: "GitHub", Icon: IconBrandGithub, color: "#8b8b93" },
]

const ICONS = TECHNOLOGIES.map(({ name, Icon, color }) => (
  <Icon key={name} size={100} stroke={1.5} color={color} />
))

/**
 * The marks of what rustx is built with and for, turning in a sphere. The
 * canvas is decoration; the names are given as a list for screen readers.
 * The cloud stops turning by itself under reduced motion.
 */
export function TechCloud() {
  const ref = useRef<HTMLDivElement>(null)
  const inView = useInView(ref, { once: true, margin: "200px" })

  return (
    <div ref={ref} className="flex size-full items-center justify-center">
      <ul className="sr-only">
        {TECHNOLOGIES.map(({ name }) => (
          <li key={name}>{name}</li>
        ))}
      </ul>
      <div
        aria-hidden="true"
        className="aspect-square w-full max-w-[18rem] [&_canvas]:size-full [&>div]:size-full"
      >
        {inView ? <IconCloud icons={ICONS} showControl={false} /> : null}
      </div>
    </div>
  )
}
