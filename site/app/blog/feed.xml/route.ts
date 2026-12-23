import { blogFeed } from "../blog-feed"
import { renderRss, xmlResponse } from "../feed"

export const revalidate = false
export const dynamic = "force-static"

export function GET() {
  return xmlResponse(renderRss(blogFeed("/blog/feed.xml")), "rss")
}
