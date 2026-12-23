import {
  IconAppWindow,
  IconBrandApple,
  IconBrandCss3,
  IconBrandDebian,
  IconBrandHtml5,
  IconBrandJavascript,
  IconBrandReact,
  IconBrandRedhat,
  IconBrandSass,
  IconBrandTypescript,
  IconBrandVscode,
  IconBrandWindows,
  IconBraces,
  IconFileText,
  IconFileTypePdf,
  IconFileTypeRs,
  IconFileTypography,
  IconFileZip,
  IconFingerprint,
  IconFile,
  IconListDetails,
  IconLock,
  IconMarkdown,
  IconPhoto,
  IconSettings,
  IconTerminal2,
  IconToml,
  IconBookmark,
  IconBrandGit,
} from "@tabler/icons-react"

import { cn } from "@/lib/utils"
import { Icons } from "@/components/icons"

type Mark = React.ComponentType<{
  className?: string
  style?: React.CSSProperties
  "aria-hidden"?: boolean
}>

/**
 * A mark, and its colour on a light and on a dark page (`dark` only where
 * `light` would be lost). No colour: the mark takes the text's colour.
 */
type Kind = { icon: Mark; light?: string; dark?: string }

const rust: Kind = { icon: IconFileTypeRs, light: "#ce412b", dark: "#f0764f" }
const rustx: Kind = { icon: Icons.rustx }
const toml: Kind = { icon: IconToml, light: "#9c4121", dark: "#e0915f" }
const json: Kind = { icon: IconBraces, light: "#a37b00", dark: "#e6c14b" }
const html: Kind = { icon: IconBrandHtml5, light: "#e34f26" }
const javascript: Kind = { icon: IconBrandJavascript, light: "#b39400", dark: "#f7df1e" }
const typescript: Kind = { icon: IconBrandTypescript, light: "#3178c6", dark: "#5a9fe8" }
const react: Kind = { icon: IconBrandReact, light: "#0a8fb3", dark: "#61dafb" }
const css: Kind = { icon: IconBrandCss3, light: "#1572b6", dark: "#3d9be0" }
const sass: Kind = { icon: IconBrandSass, light: "#cc6699" }
const markdown: Kind = { icon: IconMarkdown }
const yaml: Kind = { icon: IconSettings, light: "#cb171e", dark: "#ef5a5f" }
const shell: Kind = { icon: IconTerminal2, light: "#3e8e1f", dark: "#6fcf4a" }
const apple: Kind = { icon: IconBrandApple }
const windows: Kind = { icon: IconBrandWindows, light: "#0078d4", dark: "#3fa1ee" }
const debian: Kind = { icon: IconBrandDebian, light: "#a81d33", dark: "#e0566b" }
const redhat: Kind = { icon: IconBrandRedhat, light: "#ee0000", dark: "#ff5c5c" }
const linuxApp: Kind = { icon: IconAppWindow }
const font: Kind = { icon: IconFileTypography }
const image: Kind = { icon: IconPhoto, light: "#7c3aed", dark: "#a78bfa" }
const archive: Kind = { icon: IconFileZip }
const log: Kind = { icon: IconListDetails }
const text: Kind = { icon: IconFileText }
const checksum: Kind = { icon: IconFingerprint }
const lock: Kind = { icon: IconLock }
const pdf: Kind = { icon: IconFileTypePdf, light: "#d0312d" }
const vscode: Kind = { icon: IconBrandVscode, light: "#0065a9", dark: "#3fa1ee" }
const bookmarks: Kind = { icon: IconBookmark }
const git: Kind = { icon: IconBrandGit, light: "#f05032" }
const other: Kind = { icon: IconFile }

/** Every extension the site knows, and code-block languages as well. */
const KINDS: Record<string, Kind> = {
  rsx: rustx,
  rs: rust,
  rust,
  toml,
  json,
  jsonc: json,
  html,
  js: javascript,
  mjs: javascript,
  cjs: javascript,
  javascript,
  ts: typescript,
  mts: typescript,
  typescript,
  tsx: react,
  jsx: react,
  css,
  scss: sass,
  sass,
  md: markdown,
  mdx: markdown,
  markdown,
  yml: yaml,
  yaml,
  sh: shell,
  bash: shell,
  zsh: shell,
  shell,
  console: shell,
  ps1: shell,
  powershell: shell,
  plist: apple,
  icns: apple,
  app: apple,
  dmg: apple,
  pkg: apple,
  exe: windows,
  ico: windows,
  msi: windows,
  pdb: windows,
  deb: debian,
  rpm: redhat,
  desktop: linuxApp,
  woff: font,
  woff2: font,
  ttf: font,
  otf: font,
  png: image,
  jpg: image,
  jpeg: image,
  webp: image,
  gif: image,
  svg: image,
  bmp: image,
  avif: image,
  zip: archive,
  gz: archive,
  tgz: archive,
  tar: archive,
  xz: archive,
  vsix: vscode,
  log,
  txt: text,
  text,
  plaintext: text,
  sha256: checksum,
  lock,
  pdf,
  xbel: bookmarks,
  gitignore: git,
  gitattributes: git,
}

/** Names that look like files but are code: `console.log`, `window.app`. */
const NOT_FILES = /^(console|window|document|self|this|std|Math|JSON|event|app)\./

/**
 * The extension of a written file name (`app/page.rsx`, `Cargo.toml`,
 * `.exe`), if it is one the site has a mark for; otherwise null. A name
 * with a space, a parenthesis or a quote is code, not a file.
 */
export function fileExtension(name: string): string | null {
  const value = name.trim()
  if (!value || NOT_FILES.test(value)) return null
  const match = value.match(/^[\w@~<>\-./[\]$]*\.([A-Za-z0-9]+)$/)
  if (!match) return null
  const extension = match[1].toLowerCase()
  return extension in KINDS ? extension : null
}

/**
 * The mark of a file, from its name (`page.rsx`) or a code block's
 * language (`rust`). Code-block titles, the file tree, code comparisons
 * and file names in running text all draw it, at 1em by default.
 */
export function FileIcon({
  name,
  className,
}: {
  name: string
  className?: string
}) {
  const kind =
    KINDS[fileExtension(name) ?? ""] ?? KINDS[name.trim().toLowerCase()] ?? other
  const Mark = kind.icon
  return (
    <Mark
      aria-hidden
      data-slot="file-icon"
      className={cn(
        "size-[1em] shrink-0",
        kind.light && "text-(--file-icon-light)",
        kind.light && "dark:text-(--file-icon-dark)",
        className
      )}
      style={
        kind.light
          ? ({
              "--file-icon-light": kind.light,
              "--file-icon-dark": kind.dark ?? kind.light,
            } as React.CSSProperties)
          : undefined
      }
    />
  )
}

/**
 * The inside of an inline `<code>` that holds a file name: the mark, then
 * the name, the mark kept on the line of the name's first segment. Text
 * that is not a file name comes back as it is.
 */
export function FileName({ children }: { children: string }) {
  if (!fileExtension(children)) return <>{children}</>
  const head = children.match(/^[^/]*\/?/)?.[0] ?? ""
  return (
    <>
      <span className="whitespace-nowrap">
        <FileIcon
          name={children}
          className="mr-[0.3em] inline-block align-[-0.125em]"
        />
        {head}
      </span>
      {children.slice(head.length)}
    </>
  )
}
