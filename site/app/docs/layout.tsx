import { siteConfig } from "@/lib/config"
import { source } from "@/lib/source"
import { DocsDock } from "@/components/docs-dock"
import { DocsSidebar } from "@/components/docs-sidebar"
import { ScrollProgress } from "@/components/magicui/scroll-progress"
import { SidebarProvider } from "@/components/ui/sidebar"

export default function DocsLayout({
  children,
}: {
  children: React.ReactNode
}) {
  return (
    <div className="flex flex-1 flex-col">
      {/* How far into the page the reader is, on the header's bottom edge. */}
      <ScrollProgress
        aria-hidden="true"
        className="top-(--header-height) z-50 h-0.5"
      />
      <SidebarProvider
        className="min-h-min flex-1 items-start px-0 [--top-spacing:0] lg:grid lg:grid-cols-[var(--sidebar-width)_minmax(0,1fr)] lg:bg-[linear-gradient(to_right,transparent_calc(var(--sidebar-width)-1px),var(--border)_calc(var(--sidebar-width)-1px),var(--border)_var(--sidebar-width),transparent_var(--sidebar-width))]"
        style={
          {
            "--sidebar-width": "calc(var(--spacing) * 68)",
          } as React.CSSProperties
        }
      >
        <DocsSidebar tree={source.pageTree} />
        <div className="h-full w-full">{children}</div>
      </SidebarProvider>
      <DocsDock items={siteConfig.navItems} />
    </div>
  )
}
