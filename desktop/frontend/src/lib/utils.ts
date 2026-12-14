import { createCn } from "cn/config"

/**
 * Project class merger. The design system adds `text-*` font-size tokens
 * (`control`, `micro`, `page-title`, …) that the default merge tables do
 * not know, so an unextended merger files them under `text-color` and
 * drops the real foreground color that precedes them (e.g. the primary
 * button label). Registering the tokens under the `text` theme scale puts
 * them in `font-size`, where they merge with `text-sm`-style sizes and
 * leave colors alone.
 */
export const cn = createCn({
  extend: {
    theme: {
      text: [
        "control",
        "micro",
        "page-title",
        "section-title",
        "panel-title",
        "metric",
      ],
    },
  },
})

/**
 * Joins the ids of description/help/error elements that are actually rendered
 * into an `aria-describedby` token list. Returns `undefined` when no element
 * is present so the attribute is omitted entirely instead of referencing
 * missing ids.
 */
export function describedBy(
  ...ids: Array<string | null | undefined | false>
): string | undefined {
  const joined = ids
    .filter((id): id is string => typeof id === "string" && id.length > 0)
    .join(" ")
  return joined.length > 0 ? joined : undefined
}
