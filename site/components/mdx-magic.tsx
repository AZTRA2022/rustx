"use client"

import * as React from "react"
import { useReducedMotion } from "motion/react"

import { cn } from "@/lib/utils"
import { CodeComparison as MagicCodeComparison } from "@/components/magicui/code-comparison"
import {
  File,
  Folder,
  Tree,
  type TreeViewElement,
} from "@/components/magicui/file-tree"
import { FileIcon } from "@/components/file-icon"
import { Highlighter } from "@/components/magicui/highlighter"

/**
 * <Highlight>: a few words of a page, marked by hand (Magic UI's
 * Highlighter, rough-notation underneath). It draws when it scrolls into
 * view, and draws at once when motion is reduced.
 *
 * The colors are translucent so the same mark reads on a light and on a
 * dark page (rough-notation writes them into SVG attributes, where theme
 * variables do not resolve).
 */
export function Highlight({
  children,
  action = "underline",
  color,
}: {
  children: React.ReactNode
  action?: "underline" | "highlight" | "box" | "circle" | "bracket"
  color?: string
}) {
  const reduced = useReducedMotion()

  return (
    <Highlighter
      action={action}
      color={
        color ??
        (action === "highlight"
          ? "rgba(250, 204, 21, 0.35)"
          : "rgba(245, 158, 11, 0.85)")
      }
      strokeWidth={action === "highlight" ? 1.5 : 2}
      iterations={action === "highlight" ? 1 : 2}
      animationDuration={reduced ? 1 : 700}
      isView
    >
      {children}
    </Highlighter>
  )
}

type FileTreeNode = {
  name: string
  children?: FileTreeNode[]
}

function toElements(nodes: FileTreeNode[], parent = ""): TreeViewElement[] {
  return nodes.map((node) => {
    const id = `${parent}/${node.name}`
    return node.children
      ? {
          id,
          name: node.name,
          type: "folder",
          children: toElements(node.children, id),
        }
      : { id, name: node.name, type: "file" }
  })
}

/** The tree's nodes, each file with the mark of its extension. */
function renderNodes(elements: TreeViewElement[]): React.ReactNode {
  return elements.map((element) =>
    element.type === "folder" ? (
      <Folder key={element.id} value={element.id} element={element.name}>
        {renderNodes(element.children ?? [])}
      </Folder>
    ) : (
      <File
        key={element.id}
        value={element.id}
        fileIcon={<FileIcon name={element.name} className="size-4" />}
      >
        <span>{element.name}</span>
      </File>
    )
  )
}

function folderIds(elements: TreeViewElement[]): string[] {
  return elements.flatMap((element) =>
    element.children ? [element.id, ...folderIds(element.children)] : []
  )
}

/**
 * <FileTree>: a project layout, as folders that open and close (Magic UI's
 * File Tree). Written as nested `{ name, children }`; every folder starts
 * open, in the order given.
 */
export function FileTree({
  tree,
  className,
  "aria-label": ariaLabel = "Files",
}: {
  tree: FileTreeNode[]
  className?: string
  "aria-label"?: string
}) {
  const elements = React.useMemo(() => toElements(tree), [tree])
  const expanded = React.useMemo(() => folderIds(elements), [elements])

  return (
    <div
      data-not-typeset
      role="group"
      aria-label={ariaLabel}
      className={cn(
        "not-typeset my-6 overflow-hidden rounded-xl border bg-surface py-2 font-mono text-sm text-surface-foreground",
        className
      )}
    >
      <Tree
        elements={elements}
        initialExpandedItems={expanded}
        sort="none"
        indicator
        className="h-auto"
      >
        {renderNodes(elements)}
      </Tree>
    </div>
  )
}

/**
 * <CodeComparison>: two versions of the same code side by side (Magic
 * UI's Code Comparison), highlighted with the site's own Shiki themes.
 */
export function CodeComparison({
  before,
  after,
  language = "tsx",
  filename,
  className,
}: {
  before: string
  after: string
  language?: string
  filename: string
  className?: string
}) {
  return (
    <div data-not-typeset className={cn("not-typeset my-6", className)}>
      <MagicCodeComparison
        beforeCode={before.trim()}
        afterCode={after.trim()}
        language={language}
        filename={filename}
        lightTheme="github-light-default"
        darkTheme="vesper"
        highlightColor="color-mix(in oklab, var(--color-foreground) 8%, transparent)"
      />
    </div>
  )
}
