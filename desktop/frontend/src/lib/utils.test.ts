import { describe, expect, it } from "vitest"

import { cn, describedBy } from "./utils"

describe("cn", () => {
  it("joins truthy class values without exposing undefined or false", () => {
    const includeHidden = false
    expect(cn("flex", includeHidden && "hidden", undefined, "items-center")).toBe(
      "flex items-center",
    )
  })

  it("keeps the foreground color alongside project font-size tokens", () => {
    // Regression: the unextended merger filed text-control under
    // text-color and dropped text-primary-foreground, rendering primary
    // buttons white-on-white. The tokens must merge as font-size.
    expect(
      cn(
        "bg-primary text-primary-foreground",
        "h-9 gap-2 px-3 text-control",
      ),
    ).toBe("bg-primary text-primary-foreground h-9 gap-2 px-3 text-control")
    expect(cn("text-muted-foreground", "text-control")).toBe(
      "text-muted-foreground text-control",
    )
  })

  it("merges project font-size tokens against standard sizes", () => {
    expect(cn("text-sm", "text-control")).toBe("text-control")
    expect(cn("text-control", "text-sm")).toBe("text-sm")
  })
})

describe("describedBy", () => {
  it("joins present ids in order", () => {
    expect(describedBy("field-help", "field-error")).toBe(
      "field-help field-error",
    )
  })

  it("omits conditional ids that are not rendered", () => {
    const errorRendered = false
    expect(
      describedBy("field-help", errorRendered ? "field-error" : null),
    ).toBe("field-help")
  })

  it("returns undefined when nothing is present so the attribute is omitted", () => {
    expect(describedBy(null, undefined, false)).toBeUndefined()
    expect(describedBy()).toBeUndefined()
  })
})
