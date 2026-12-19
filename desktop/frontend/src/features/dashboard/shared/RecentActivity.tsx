import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table"
import { executionStatusVariant, recordedOutcomeVariant } from "@/lib/execution-status"
import type { CredentialActivityRow, ExecutionRow } from "../contracts"
import { EmptyAnalytics } from "./EmptyAnalytics"
import { formatDuration, formatTimestamp, humanizeEnum } from "./format"

function OutcomeBadge({ outcome }: { outcome: string }) {
  return <Badge variant={recordedOutcomeVariant(outcome)}>{humanizeEnum(outcome)}</Badge>
}

export function CredentialActivityTable({
  rows,
  onOpenRow,
  emptyTitle = "No recent activity",
  emptyDescription = "No credential activity was recorded in this period.",
}: {
  rows: CredentialActivityRow[]
  /** Opens the sanitized record in a detail drawer. */
  onOpenRow?: (row: CredentialActivityRow) => void
  emptyTitle?: string
  emptyDescription?: string
}) {
  if (rows.length === 0) {
    return <EmptyAnalytics title={emptyTitle} description={emptyDescription} />
  }
  return (
    <Table wide>
      <TableHeader>
        <TableRow>
          <TableHead>Time</TableHead>
          <TableHead>Credential</TableHead>
          <TableHead>Operation</TableHead>
          <TableHead>Source</TableHead>
          <TableHead>Result</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map((row, index) => (
          <TableRow key={`${row.timestamp}-${row.operation}-${index}`}>
            <TableCell family="technical" tone="muted" numeric className="whitespace-nowrap">
              {formatTimestamp(row.timestamp)}
            </TableCell>
            <TableCell
              size="control"
              clip
              className="max-w-48"
              title={row.credentialName ?? row.credentialId ?? "Vault-wide"}
            >
              {onOpenRow ? (
                <Button
                  type="button"
                  variant="link"
                  size="bare"
                  className="max-w-full min-w-0 justify-start text-left"
                  onClick={() => onOpenRow(row)}
                >
                  {row.credentialName ?? row.credentialId ?? "Vault-wide"}
                </Button>
              ) : (
                (row.credentialName ?? row.credentialId ?? "Vault-wide")
              )}
            </TableCell>
            <TableCell size="control">{humanizeEnum(row.operation)}</TableCell>
            <TableCell tone="muted">{humanizeEnum(row.source)}</TableCell>
            <TableCell>
              <OutcomeBadge outcome={row.result} />
            </TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  )
}

export function ExecutionTable({
  rows,
  onOpen,
}: {
  rows: ExecutionRow[]
  onOpen: (executionId: string) => void
}) {
  if (rows.length === 0) {
    return <EmptyAnalytics title="No executions" description="No managed execution was recorded in this period." />
  }
  return (
    <Table wide>
      <TableHeader>
        <TableRow>
          <TableHead>Requested</TableHead>
          <TableHead>Project</TableHead>
          <TableHead>Environment</TableHead>
          <TableHead>Status</TableHead>
          <TableHead>Duration</TableHead>
          <TableHead>Agent</TableHead>
          <TableHead className="text-right">Detail</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map((row) => (
          <TableRow key={row.executionId}>
            <TableCell family="technical" tone="muted" numeric className="whitespace-nowrap">
              {formatTimestamp(row.requestedAt)}
            </TableCell>
            <TableCell size="control" clip className="max-w-40" title={row.projectName}>{row.projectName}</TableCell>
            <TableCell
              tone="muted"
              clip
              className="max-w-32"
              title={row.environmentNames.join(", ") || "None"}
            >
              {row.environmentNames.join(", ") || "None"}
            </TableCell>
            <TableCell>
              <Badge variant={executionStatusVariant(row.status)}>
                {humanizeEnum(row.status)}
              </Badge>
            </TableCell>
            <TableCell numeric>{formatDuration(row.durationMs)}</TableCell>
            <TableCell
              family="technical"
              tone="muted"
              clip
              className="max-w-32"
              title={row.agentId ?? "Unknown"}
            >
              {row.agentId ?? "Unknown"}
            </TableCell>
            <TableCell className="text-right">
              <Button type="button" variant="ghost" size="sm" onClick={() => onOpen(row.executionId)}>
                Inspect
              </Button>
            </TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  )
}
