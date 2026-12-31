/**
 * Structured data for search engines and answer engines (schema.org, as
 * JSON-LD). Rendered on the server, in the page's HTML.
 */
export function JsonLd({ data }: { data: Record<string, unknown> }) {
  return (
    <script
      type="application/ld+json"
      // `<` escaped: a "</script>" in a description cannot end the tag.
      dangerouslySetInnerHTML={{ __html: JSON.stringify(data).replace(/</g, "\\u003c") }}
    />
  )
}
