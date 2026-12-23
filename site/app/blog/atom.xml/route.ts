import { blogFeed } from "../blog-feed"
import { renderAtom, xmlResponse } from "../feed"

export const revalidate = false
export const dynamic = "force-static"

export function GET() {
  return xmlResponse(renderAtom(blogFeed("/blog/atom.xml")), "atom")
}
