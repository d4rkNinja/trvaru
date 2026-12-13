import { sanitizeDisplayText } from "@/features/onboarding/contracts/validation"
import type { UsageExecution } from "../service"

/**
 * Sanitized activity-export builder for the Usage screen. Kept free of
 * components so UsageScreen.tsx stays component-only for React Fast
 * Refresh.
 */

export type ActivityExportFormat = "csv" | "json" | "markdown"

/**
 * Sanitized metadata export of the currently filtered executions. Rows
 * carry engine metadata only (no values exist in these DTOs); control
 * characters are stripped so exported text cannot smuggle terminal or
 * markdown structure, and CSV cells are quoted/escaped structurally. The
 * coverage note is embedded in every format (comment lines in CSV/JSON,
 * header in Markdown) so an exported file never overclaims completeness.
 */
export function buildActivityExport(
  executions: UsageExecution[],
  format: ActivityExportFormat,
  meta: { exportedAt: string; vaultId?: string; retentionNote?: string },
): { fileName: string; mimeType: string; contents: string } {
  const date = meta.exportedAt.slice(0, 10)
  const coverageNote =
    "Recorded managed executions only. Denied attempts rejected before a durable execution context exists, " +
    "credential reveal/copy, and other unrecorded operations do not appear. Absence of a row " +
    "is not proof that nothing happened." +
    (meta.retentionNote ? ` ${meta.retentionNote}` : "")
  const rows = executions.map((execution) => ({
    id: execution.id,
    correlationId: execution.correlationId ?? "",
    project: execution.projectName,
    environments: execution.environmentNames.join("; "),
    executable: sanitizeDisplayText(execution.executable, 512),
    status: execution.status,
    requestedAt: execution.requestedAt,
    startedAt: execution.startedAt ?? "",
    completedAt: execution.completedAt ?? "",
    durationMs: execution.durationMs ?? "",
    exitCode: execution.exitCode ?? "",
    failureClassification: execution.failureClassification ?? "",
    runConfigurationId: execution.runConfigurationId ?? "",
    runConfigurationName: execution.runConfigurationName ?? "",
    authorizedVariables: execution.authorizedVariableCount ?? "",
    deliveredVariables: execution.deliveredVariableCount ?? "",
    credentialReferences: execution.credentialReferenceCount ?? "",
    conflictStrategy: execution.conflictStrategy ?? "",
    overriddenVariables: execution.overriddenVariableCount ?? "",
    agentId: execution.agentId ?? "",
    requestSource: execution.requestSource ?? "",
  }))
  if (format === "json") {
    return {
      fileName: `trvaru-runtime-activity-${date}.json`,
      mimeType: "application/json;charset=utf-8",
      contents: JSON.stringify(
        { exportedAt: meta.exportedAt, vaultId: meta.vaultId ?? null, coverage: coverageNote, executions: rows },
        null,
        2,
      ),
    }
  }
  const header = Object.keys(rows[0] ?? { id: "id" })
  const cell = (value: string | number) => {
    const text = sanitizeDisplayText(String(value), 1024)
    return /[",\n\r]/.test(text) ? `"${text.replaceAll('"', '""')}"` : text
  }
  if (format === "csv") {
    const lines = [
      `# Trvaru Runtime Activity export`,
      `# Exported: ${meta.exportedAt}`,
      `# Executions: ${rows.length}`,
      `# ${coverageNote}`,
      header.map(cell).join(","),
    ]
    for (const row of rows) lines.push(header.map((key) => cell(row[key as keyof typeof row])).join(","))
    return {
      fileName: `trvaru-runtime-activity-${date}.csv`,
      mimeType: "text/csv;charset=utf-8",
      contents: `${lines.join("\n")}\n`,
    }
  }
  const lines = [
    "# Trvaru Runtime Activity export",
    "",
    `Exported: ${meta.exportedAt}`,
    `Executions: ${rows.length}`,
    "",
    coverageNote,
    "",
    `| ${header.join(" | ")} |`,
    `| ${header.map(() => "---").join(" | ")} |`,
    ...rows.map(
      (row) =>
        `| ${header.map((key) => cell(row[key as keyof typeof row]).replaceAll("|", "\\|")).join(" | ")} |`,
    ),
  ]
  return {
    fileName: `trvaru-runtime-activity-${date}.md`,
    mimeType: "text/markdown;charset=utf-8",
    contents: `${lines.join("\n")}\n`,
  }
}

