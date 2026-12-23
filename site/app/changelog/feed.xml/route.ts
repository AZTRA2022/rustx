import { renderRss, xmlResponse } from "@/app/blog/feed"
import { readChangelog } from "@/lib/changelog"

import { changelogFeed } from "./changelog-feed"

export const revalidate = false
export const dynamic = "force-static"

export function GET() {
  return xmlResponse(renderRss(changelogFeed(readChangelog())), "rss")
}
