"use client"

import * as React from "react"
import { useReducedMotion } from "motion/react"

import {
  CoolMode,
  type CoolParticleOptions,
} from "@/components/magicui/cool-mode"

// One object for the life of the module: CoolMode re-binds when it changes.
const OPTIONS: CoolParticleOptions = { size: 10, speedUp: 12, speedHorz: 4 }

/**
 * A few particles from a copy button while it is pressed (Magic UI's
 * CoolMode). With reduced motion, the button is returned untouched.
 */
export function CopyParticles({ children }: { children: React.ReactNode }) {
  const reduced = useReducedMotion()

  // Same <span> either way, so the server HTML and the first client
  // render match whatever the motion setting turns out to be.
  if (reduced !== false) {
    return <span>{children}</span>
  }

  return <CoolMode options={OPTIONS}>{children}</CoolMode>
}
