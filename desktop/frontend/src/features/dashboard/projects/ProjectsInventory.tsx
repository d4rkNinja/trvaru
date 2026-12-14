import { Plus, Star } from "lucide-react"

import { PageBody, PageHeader } from "@/components/layout/page"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table"
import { EntityIcon } from "@/components/pickers"
import type { ProjectSummary } from "@/features/projects/service"
import { EmptyAnalytics, formatTimestamp } from "../shared"

/**
 * All Projects inventory.
 *
 * Lists only recorded project metadata from the project service; counts are
 * the backend's real environment and variable counts.
 */
export function ProjectsInventory({
  projects,
  loading,
  onOpenProject,
  onCreate,
}: {
  projects: ProjectSummary[]
  loading: boolean
  onOpenProject: (name: string) => void
  onCreate: () => void
}) {
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <PageHeader
        title="All Projects"
        description="Every project in this vault with its recorded environments and variables."
        actions={
          <Button type="button" size="sm" onClick={onCreate}>
            <Plus aria-hidden="true" /> New project
          </Button>
        }
        className="@max-[28rem]:px-2"
      />
      {/* Flush body sits inside this screen's own inset: restoring the page
          gutter on this pane keeps the table aligned with the title row. */}
      <PageBody flush className="min-w-0 flex-1 overflow-x-clip overflow-y-auto px-(--spacing-page-x) @max-[28rem]:px-2">
      {loading ? (
        <div className="grid gap-2" aria-busy="true">
          <Skeleton className="h-10 w-full" />
          <Skeleton className="h-10 w-full" />
        </div>
      ) : projects.length === 0 ? (
        <EmptyAnalytics
          title="No projects yet"
          description="Create a project to group environments and variables."
          action={
            <Button type="button" size="sm" variant="outline" className="mt-2" onClick={onCreate}>
              Create project
            </Button>
          }
        />
      ) : (
        // Fixed rhythm rows (one density row + hairline border): name +
        // description line, counts right-aligned tabular numerals, state
        // color reserved for status. Narrow keeps Project, Environments,
        // Variables; Updated hides first, then counts wrap under the name.
        <div className="min-w-0 rounded-surface border">
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Project</TableHead>
                <TableHead className="w-28 text-right">Environments</TableHead>
                <TableHead className="w-24 text-right">Variables</TableHead>
                <TableHead className="hidden w-36 @min-[48rem]:table-cell">Updated</TableHead>
                <TableHead className="w-20 text-right">Open</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {projects.map((project) => (
                // Fixed-h row rhythm: the header is one density-row; body
                // rows are one density-row (py included in the height) plus
                // the hairline bottom border, so rows stay uniform at every
                // width without measuring content.
                <TableRow key={project.id} className="h-(--density-row)">
                  <TableCell className="min-w-0">
                    <span className="flex min-w-0 items-center gap-1.5">
                      <EntityIcon icon={project.icon} color={project.color} className="size-3.5 shrink-0" />
                      <span className="min-w-0 flex-1 truncate font-medium text-sm leading-5" title={project.name}>
                        {project.name}
                      </span>
                      {project.defaultEnvironmentId ? (
                        <Star
                          className="size-3 shrink-0 fill-current text-muted-foreground"
                          aria-label="Has a default environment"
                        />
                      ) : null}
                    </span>
                    {project.description ? (
                      <span className="block truncate text-xs text-muted-foreground" title={project.description}>
                        {project.description}
                      </span>
                    ) : (
                      <span className="block truncate text-xs text-muted-foreground" aria-hidden="true">
                        {project.environmentCount} environments · {project.variableCount} variables
                      </span>
                    )}
                  </TableCell>
                  <TableCell family="mono" numeric className="w-28 text-right">
                    {project.environmentCount}
                  </TableCell>
                  <TableCell family="mono" numeric className="w-24 text-right">
                    {project.variableCount}
                  </TableCell>
                  <TableCell tone="muted" className="hidden w-36 @min-[48rem]:table-cell">
                    {formatTimestamp(project.updatedAt)}
                  </TableCell>
                  <TableCell className="w-20 text-right">
                    <Button type="button" variant="ghost" size="sm" onClick={() => onOpenProject(project.name)}>
                      Open
                    </Button>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      )}
      </PageBody>
    </div>
  )
}
