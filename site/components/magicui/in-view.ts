"use client"

// One IntersectionObserver per root margin, shared by every element that asks:
// a page with dozens of animated callouts or beams keeps one observer, not dozens.
// Used to pause the effects of this folder while they are off screen.

type Listener = (inView: boolean) => void

const observers = new Map<
  string,
  {
    observer: IntersectionObserver
    listeners: Map<Element, Set<Listener>>
    last: WeakMap<Element, boolean>
  }
>()

function shared(rootMargin: string) {
  let entry = observers.get(rootMargin)
  if (!entry) {
    const listeners = new Map<Element, Set<Listener>>()
    const last = new WeakMap<Element, boolean>()
    const observer = new IntersectionObserver(
      (entries) => {
        for (const { target, isIntersecting } of entries) {
          last.set(target, isIntersecting)
          for (const listener of listeners.get(target) ?? []) {
            listener(isIntersecting)
          }
        }
      },
      { rootMargin }
    )
    entry = { observer, listeners, last }
    observers.set(rootMargin, entry)
  }
  return entry
}

/**
 * Calls `listener` with true when `element` comes within `rootMargin` of the
 * viewport, and with false when it leaves. Returns the function that stops it.
 * Without IntersectionObserver, the element is taken as always in view.
 */
export function observeInView(
  element: Element,
  listener: Listener,
  rootMargin = "0px"
): () => void {
  if (typeof IntersectionObserver === "undefined") {
    listener(true)
    return () => {}
  }
  const { observer, listeners, last } = shared(rootMargin)
  let set = listeners.get(element)
  if (!set) {
    set = new Set()
    listeners.set(element, set)
    observer.observe(element)
  } else if (last.has(element)) {
    // Already observed: the observer will not call again until it changes.
    listener(last.get(element)!)
  }
  set.add(listener)
  return () => {
    set.delete(listener)
    if (set.size === 0) {
      listeners.delete(element)
      last.delete(element)
      observer.unobserve(element)
    }
  }
}
