"use client"

import { useEffect } from "react"
import { usePathname } from "next/navigation"

import { observeInView } from "@/components/magicui/in-view"
import { isSoftwareRendering } from "@/components/magicui/render-budget"

/**
 * Holds still every endless CSS animation of the page while it is off
 * screen. (A hidden tab needs nothing: the browser stops drawing it, and
 * CSS animations and requestAnimationFrame with it.)
 *
 * Magic UI draws most of its effects with infinite CSS animations (shiny
 * text, marquees, orbits, meteors, ripples, shine borders...). Many of them
 * move a background, which the browser repaints on the main thread every
 * frame, seen or not: a page of them never lets the browser rest. Each
 * element that runs one gets `data-offscreen` while it is out of view, and
 * a rule in globals.css pauses its animations (and its pseudo-elements'),
 * so CSS states such as a marquee's pause-on-hover still apply.
 *
 * It finds the animations from `document.getAnimations()` when a page is
 * shown and from `animationstart` afterwards, so components need not know.
 */
export function MotionGovernor() {
  const pathname = usePathname()

  // Without a GPU every filter is computed on the processor: globals.css
  // then drops the blur of the entrance animations, which ran over whole
  // sections as they scrolled in (html[data-low-power]).
  useEffect(() => {
    if (isSoftwareRendering()) {
      document.documentElement.setAttribute("data-low-power", "")
    }
  }, [])

  useEffect(() => {
    const watched = new Map<Element, () => void>()

    const watch = (element: Element) => {
      if (watched.has(element) || !element.isConnected) return
      // The parent is watched, not the element: an animation may carry its
      // element out of a clipping box and back (a meteor starts above its
      // header), and paused out there it would never be seen again. A
      // margin, so an effect is already moving when it scrolls in.
      const stop = observeInView(
        element.parentElement ?? element,
        (inView) => {
          if (inView) element.removeAttribute("data-offscreen")
          else element.setAttribute("data-offscreen", "")
        },
        "100px"
      )
      watched.set(element, stop)
    }

    const consider = (animation: Animation) => {
      if (!(animation instanceof CSSAnimation)) return
      const timing = animation.effect?.getTiming()
      if (!timing || timing.iterations !== Infinity) return
      const target = (animation.effect as KeyframeEffect | null)?.target
      if (target) watch(target)
    }

    const scan = () => {
      for (const animation of document.getAnimations()) consider(animation)
      // Forget the elements React has removed.
      for (const [element, stop] of watched) {
        if (!element.isConnected) {
          stop()
          watched.delete(element)
        }
      }
    }

    const onStart = (event: AnimationEvent) => {
      const target = event.target
      if (!(target instanceof Element) || watched.has(target)) return
      for (const animation of target.getAnimations()) consider(animation)
    }

    // After the page's first paint, and once more when lazy parts are in.
    const first = window.setTimeout(scan, 300)
    const second = window.setTimeout(scan, 2500)
    document.addEventListener("animationstart", onStart, true)

    return () => {
      window.clearTimeout(first)
      window.clearTimeout(second)
      document.removeEventListener("animationstart", onStart, true)
      for (const [element, stop] of watched) {
        stop()
        element.removeAttribute("data-offscreen")
      }
      watched.clear()
    }
  }, [pathname])

  return null
}
