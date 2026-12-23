import { getPosts } from "@/lib/blog"
import { siteUrl } from "@/lib/site-url"

import type { Feed } from "./feed"

/** The blog as a feed, one entry per post, newest first. */
export function blogFeed(self: string): Feed {
  return {
    title: "rustx blog",
    description: "Posts about the rustx releases and the work behind them.",
    link: siteUrl("/blog"),
    self: siteUrl(self),
    entries: getPosts().map((post) => ({
      title: post.title,
      link: siteUrl(`/blog/${post.slug}`),
      date: post.date,
      description: post.description,
    })),
  }
}
