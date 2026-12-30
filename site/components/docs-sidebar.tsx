"use client";

import * as React from "react";
import Link from "next/link";
import { usePathname } from "next/navigation";

import { DOCS_SIDEBAR_SCROLL_STORAGE_KEY } from "@/lib/docs-sidebar-scroll";
import { getPagesFromFolder } from "@/lib/page-tree";
import type { source } from "@/lib/source";
import {
  Sidebar,
  SidebarContent,
  SidebarGroup,
  SidebarGroupContent,
  SidebarGroupLabel,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
} from "@/components/ui/sidebar";
import { useCanScrollDown } from "@/hooks/use-can-scroll-down";

function readScrollState() {
  try {
    return JSON.parse(
      sessionStorage.getItem(DOCS_SIDEBAR_SCROLL_STORAGE_KEY) ?? "",
    ) as { pathname: string; scrollTop: number };
  } catch {
    return null;
  }
}

function saveScrollState(container: HTMLElement) {
  try {
    sessionStorage.setItem(
      DOCS_SIDEBAR_SCROLL_STORAGE_KEY,
      JSON.stringify({
        pathname: location.pathname,
        scrollTop: container.scrollTop,
      }),
    );
  } catch {}
}

function getActiveItem(container: HTMLElement) {
  const items = container.querySelectorAll<HTMLElement>('[data-active="true"]');
  let active: HTMLElement | null = null;
  let activePathLength = -1;
  let activeDistance = Infinity;
  const containerRect = container.getBoundingClientRect();
  const containerCenter = containerRect.top + container.clientHeight / 2;

  for (const item of items) {
    const link = item.querySelector<HTMLAnchorElement>("a[href]");
    const href = item.getAttribute("href") ?? link?.getAttribute("href");
    const pathLength = href?.length ?? 0;
    const itemRect = item.getBoundingClientRect();
    const distance = Math.abs(
      itemRect.top + itemRect.height / 2 - containerCenter,
    );

    if (
      pathLength > activePathLength ||
      (pathLength === activePathLength && distance < activeDistance)
    ) {
      active = item;
      activePathLength = pathLength;
      activeDistance = distance;
    }
  }

  return active;
}

export function DocsSidebar({
  tree,
  ...props
}: React.ComponentProps<typeof Sidebar> & { tree: typeof source.pageTree }) {
  const pathname = usePathname();
  const contentRef = React.useRef<HTMLDivElement>(null);
  const canScrollDown = useCanScrollDown(contentRef);

  React.useLayoutEffect(() => {
    const container = contentRef.current;

    if (!container) {
      return;
    }

    const scrollState = readScrollState();

    if (scrollState?.pathname === pathname) {
      container.scrollTop = scrollState.scrollTop;
    } else {
      const active = getActiveItem(container);

      if (active) {
        const containerRect = container.getBoundingClientRect();
        const activeRect = active.getBoundingClientRect();

        if (
          activeRect.top < containerRect.top ||
          activeRect.bottom > containerRect.bottom
        ) {
          container.scrollTop +=
            activeRect.top -
            containerRect.top -
            (container.clientHeight - activeRect.height) / 2;
        }
      }
    }

    saveScrollState(container);
  }, [pathname]);

  React.useEffect(() => {
    const container = contentRef.current;

    if (!container) {
      return;
    }

    const onScroll = () => saveScrollState(container);
    container.addEventListener("scroll", onScroll, { passive: true });
    return () => container.removeEventListener("scroll", onScroll);
  }, []);

  return (
    <Sidebar
      className="sticky top-(--header-height) z-30 hidden h-[calc(100svh-var(--header-height))] w-full overflow-hidden overscroll-none bg-transparent [--sidebar-menu-width:--spacing(56)] lg:flex"
      collapsible="none"
      {...props}
    >
      <SidebarContent
        ref={contentRef}
        data-docs-sidebar-content=""
        className="w-full scroll-fade scrollbar-none overflow-x-hidden pt-8 pr-4 pl-5"
      >
        {tree.children.map((item, index) => {
          if (item.type === "page") {
            return (
              <SidebarGroup key={item.url}>
                <SidebarGroupContent>
                  <SidebarMenu>
                    <SidebarMenuItem>
                      <SidebarMenuButton
                        asChild
                        isActive={item.url === pathname}
                        className="relative h-8 w-full overflow-visible rounded-none px-3 text-[13px] font-normal text-muted-foreground hover:bg-transparent hover:text-foreground data-[active=true]:bg-invert data-[active=true]:font-medium data-[active=true]:text-invert-foreground"
                      >
                        <Link href={item.url}>{item.name}</Link>
                      </SidebarMenuButton>
                    </SidebarMenuItem>
                  </SidebarMenu>
                </SidebarGroupContent>
              </SidebarGroup>
            );
          }

          // A separator has no children: it has nothing to draw.
          if (item.type !== "folder") {
            return null;
          }

          return (
            <SidebarGroup key={item.$id ?? index}>
              <SidebarGroupLabel className="hud-label h-7 rounded-none px-3 text-faint">
                {item.name}
              </SidebarGroupLabel>
              <SidebarGroupContent>
                <SidebarMenu className="gap-px">
                  {getPagesFromFolder(item).map((page) => (
                    <SidebarMenuItem key={page.url}>
                      <SidebarMenuButton
                        asChild
                        isActive={page.url === pathname}
                        className="relative h-8 w-full overflow-visible rounded-none px-3 text-[13px] font-normal text-muted-foreground hover:bg-transparent hover:text-foreground data-[active=true]:bg-invert data-[active=true]:font-medium data-[active=true]:text-invert-foreground"
                      >
                        <Link href={page.url}>
                          {page.name}
                        </Link>
                      </SidebarMenuButton>
                    </SidebarMenuItem>
                  ))}
                </SidebarMenu>
              </SidebarGroupContent>
            </SidebarGroup>
          );
        })}
      </SidebarContent>
      {/* More pages below: the last visible ones blur away instead of being cut. */}
      {canScrollDown && (
        // A fade, not Magic UI's ProgressiveBlur: five backdrop-filter layers
        // in a sticky column were blurred again on every scrolled frame of the
        // page, the main cost of scrolling the docs without a GPU.
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-x-0 bottom-0 z-10 h-12 bg-linear-to-b from-transparent to-background"
        />
      )}
    </Sidebar>
  );
}
