import { describe, expect, it } from "vitest"

import { buildCommand, quoteArgument } from "./command-line"

describe("execution command builder", () => {
  it("quotes only arguments that need it", () => {
    expect(quoteArgument("plain")).toBe("plain")
    expect(quoteArgument("two words")).toBe("'two words'")
    expect(quoteArgument("a'b")).toBe("'a'\\''b'")
    expect(quoteArgument("")).toBe("''")
  })

  it("builds the equivalent CLI command with ordered environments and argv", () => {
    expect(
      buildCommand({
        project: "Backend API",
        environments: ["dev", "prod"],
        executable: "/bin/echo",
        arguments: ["hello world", "--flag=value"],
      }),
    ).toBe("kavrix run --project 'Backend API' --environment dev --environment prod --confirm -- /bin/echo 'hello world' --flag=value")
  })

  it("omits authoritative configuration fields from the equivalent CLI command", () => {
    expect(
      buildCommand({
        project: "Backend API",
        environments: ["dev"],
        executable: "stale-renderer-value",
        arguments: ["must-not-leak"],
        runConfigurationId: "runconfig_1",
        workingDirectory: "/work/demo",
        dryRun: true,
      }),
    ).toBe("kavrix run --project 'Backend API' --run-config runconfig_1 --working-directory /work/demo --dry-run")
  })

})
