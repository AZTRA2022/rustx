"use client"

import React, { useCallback, useEffect, useMemo, useRef, useState } from "react"

import { cn } from "@/lib/utils"

const FLICKER_FPS = 15

interface FlickeringGridProps extends React.HTMLAttributes<HTMLDivElement> {
  /** Size of each square in the grid. */
  squareSize?: number
  /** Gap between squares in the grid. */
  gridGap?: number
  /** Probability of a square flickering. */
  flickerChance?: number
  /** Color of the squares. */
  color?: string
  /** Width of the canvas. */
  width?: number
  /** Height of the canvas. */
  height?: number
  /** Additional CSS classes for the canvas. */
  className?: string
  /** Maximum opacity of the squares. */
  maxOpacity?: number
}

export const FlickeringGrid: React.FC<FlickeringGridProps> = ({
  squareSize = 4,
  gridGap = 6,
  flickerChance = 0.3,
  color = "rgb(0, 0, 0)",
  width,
  height,
  className,
  maxOpacity = 0.3,
  ...props
}) => {
  const canvasRef = useRef<HTMLCanvasElement>(null)
  const containerRef = useRef<HTMLDivElement>(null)
  const [isInView, setIsInView] = useState(false)
  const [canvasSize, setCanvasSize] = useState({ width: 0, height: 0 })

  const memoizedColor = useMemo(() => {
    const toRGBA = (color: string) => {
      if (typeof window === "undefined") {
        return `rgba(0, 0, 0,`
      }
      const canvas = document.createElement("canvas")
      canvas.width = canvas.height = 1
      const ctx = canvas.getContext("2d")
      if (!ctx) return "rgba(255, 0, 0,"
      ctx.fillStyle = color
      ctx.fillRect(0, 0, 1, 1)
      const [r, g, b] = Array.from(ctx.getImageData(0, 0, 1, 1).data)
      return `rgba(${r}, ${g}, ${b},`
    }
    return toRGBA(color)
  }, [color])

  const setupCanvas = useCallback(
    (canvas: HTMLCanvasElement, width: number, height: number) => {
      // At most 1.5 device pixels per CSS pixel: the squares are a few
      // pixels wide, and every one is redrawn on each flicker.
      const dpr = Math.min(window.devicePixelRatio || 1, 1.5)
      canvas.width = width * dpr
      canvas.height = height * dpr
      canvas.style.width = `${width}px`
      canvas.style.height = `${height}px`
      const cols = Math.ceil(width / (squareSize + gridGap))
      const rows = Math.ceil(height / (squareSize + gridGap))

      const squares = new Float32Array(cols * rows)
      for (let i = 0; i < squares.length; i++) {
        squares[i] = Math.random() * maxOpacity
      }

      return { cols, rows, squares, dpr }
    },
    [squareSize, gridGap, maxOpacity]
  )

  // Returns the squares that changed, so only those are drawn again.
  const updateSquares = useCallback(
    (squares: Float32Array, deltaTime: number, changed: number[]) => {
      changed.length = 0
      for (let i = 0; i < squares.length; i++) {
        if (Math.random() < flickerChance * deltaTime) {
          squares[i] = Math.random() * maxOpacity
          changed.push(i)
        }
      }
      return changed
    },
    [flickerChance, maxOpacity]
  )

  // The whole grid once (`only` null), then only the squares that flickered:
  // a few dozen a frame instead of every square of the canvas, which on a
  // processor without a GPU took longer than a frame by itself.
  const drawGrid = useCallback(
    (
      ctx: CanvasRenderingContext2D,
      width: number,
      height: number,
      cols: number,
      rows: number,
      squares: Float32Array,
      dpr: number,
      only: number[] | null = null
    ) => {
      const size = squareSize * dpr
      const step = (squareSize + gridGap) * dpr
      const paint = (index: number) => {
        const x = Math.floor(index / rows) * step
        const y = (index % rows) * step
        ctx.fillStyle = `${memoizedColor}${squares[index]})`
        ctx.fillRect(x, y, size, size)
      }

      if (only) {
        for (const index of only) {
          ctx.clearRect(
            Math.floor(index / rows) * step,
            (index % rows) * step,
            size,
            size
          )
          paint(index)
        }
        return
      }

      ctx.clearRect(0, 0, width, height)
      for (let index = 0; index < cols * rows; index++) paint(index)
    },
    [memoizedColor, squareSize, gridGap]
  )

  useEffect(() => {
    const canvas = canvasRef.current
    const container = containerRef.current
    const ctx = canvas?.getContext("2d") ?? null
    let animationFrameId: number | null = null
    let resizeObserver: ResizeObserver | null = null
    let intersectionObserver: IntersectionObserver | null = null
    let gridParams: ReturnType<typeof setupCanvas> | null = null

    if (canvas && container && ctx) {
      const updateCanvasSize = () => {
        const newWidth = width || container.clientWidth
        const newHeight = height || container.clientHeight
        setCanvasSize({ width: newWidth, height: newHeight })
        gridParams = setupCanvas(canvas, newWidth, newHeight)
      }

      updateCanvasSize()

      // A flicker is a few changes a second: the grid is drawn at most
      // FLICKER_FPS times a second, not on every display frame (each draw
      // fills thousands of squares from script). With no flicker it is drawn
      // once.
      let lastTime = 0
      let drawnFor: ReturnType<typeof setupCanvas> | null = null
      const changed: number[] = []
      const animate = (time: number) => {
        if (!isInView || !gridParams) return

        if (lastTime !== 0 && time - lastTime < 1000 / FLICKER_FPS) {
          animationFrameId = requestAnimationFrame(animate)
          return
        }
        const first = lastTime === 0 || drawnFor !== gridParams
        const deltaTime = lastTime === 0 ? 0 : (time - lastTime) / 1000
        lastTime = time

        const only = first
          ? null
          : updateSquares(gridParams.squares, deltaTime, changed)
        drawGrid(
          ctx,
          canvas.width,
          canvas.height,
          gridParams.cols,
          gridParams.rows,
          gridParams.squares,
          gridParams.dpr,
          only
        )
        drawnFor = gridParams
        if (flickerChance > 0) animationFrameId = requestAnimationFrame(animate)
      }

      resizeObserver = new ResizeObserver(() => {
        updateCanvasSize()
      })
      resizeObserver.observe(container)

      intersectionObserver = new IntersectionObserver(
        (entries) => {
          setIsInView(entries.at(-1)?.isIntersecting ?? false)
        },
        { threshold: 0 }
      )
      intersectionObserver.observe(canvas)

      if (isInView) {
        animationFrameId = requestAnimationFrame(animate)
      }
    }

    return () => {
      if (animationFrameId !== null) {
        cancelAnimationFrame(animationFrameId)
      }
      if (resizeObserver) {
        resizeObserver.disconnect()
      }
      if (intersectionObserver) {
        intersectionObserver.disconnect()
      }
    }
  }, [setupCanvas, updateSquares, drawGrid, width, height, isInView])

  return (
    <div
      ref={containerRef}
      className={cn(`h-full w-full ${className}`)}
      {...props}
    >
      {/* Its own layer (will-change): without a GPU a 2D canvas is painted
          into the page, and each flicker repainted everything around it. */}
      <canvas
        ref={canvasRef}
        className="pointer-events-none will-change-transform"
        style={{
          width: canvasSize.width,
          height: canvasSize.height,
        }}
      />
    </div>
  )
}
