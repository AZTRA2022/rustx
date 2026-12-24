"use client"

// How much drawing the machine can afford. Without a GPU, or with the
// GPU blocked, Chrome draws WebGL on the processor (SwiftShader, llvmpipe):
// a shader over a whole section then costs more than a frame, and a page
// with a globe and a moving grid falls to a few frames a second, scrolling
// included. On such machines the WebGL effects of this folder draw a few
// frames a second instead of sixty; they look the same at rest.

let software: boolean | null = null

/** True when WebGL is drawn on the processor, or missing. Asked once. */
export function isSoftwareRendering(): boolean {
  if (software !== null) return software
  if (typeof document === "undefined") return false
  try {
    const canvas = document.createElement("canvas")
    const gl = canvas.getContext("webgl")
    if (!gl) return (software = true)
    const info = gl.getExtension("WEBGL_debug_renderer_info")
    const renderer = info
      ? String(gl.getParameter(info.UNMASKED_RENDERER_WEBGL))
      : ""
    gl.getExtension("WEBGL_lose_context")?.loseContext()
    software = /swiftshader|llvmpipe|softpipe|software|basic render/i.test(
      renderer
    )
  } catch {
    software = false
  }
  return software
}

/** Frames a second for a decorative WebGL loop on a software renderer. */
export const SOFTWARE_FPS = 12
