import { useMemo, useState } from "react"
import { Search, Settings2, ShieldCheck } from "lucide-react"

import { DetailItem, DetailList } from "@/components/layout/section"
import { PageBody } from "@/components/layout/page"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { TooltipProvider } from "@/components/ui/tooltip"
import { useVisibleRefresh } from "@/hooks/use-visible-refresh"
import { recordedOutcomeVariant } from "@/lib/execution-status"

import type { CredentialActivityRow, DashboardRequest, SeriesBucket } from "../contracts"
import type { DashboardService } from "../service"
import {
  ActivityHeatmap,
  CREDENTIALS_LAYOUT_KEY,
  CREDENTIAL_HEALTH_GROUPS,
  ChartFrame,
  ComparisonSelector,
  CredentialActivityTable,
  CredentialHealthFindings,
  DashboardCoverage,
  DashboardCustomizeDialog,
  DashboardErrorState,
  DashboardHeader,
  DashboardLoadingSkeleton,
  DashboardRangeFilter,
  DashboardToolbar,
  DetailDrawer,
  DistributionBar,
  DistributionRowsChart,
  EmptyAnalytics,
  HourlyActivityHeatmap,
  MetricStrip,
  OPERATION_COLORS,
  SEMANTIC_COLORS,
  SectionHeading,
  TimeSeriesChart,
  displayZoneName,
  formatBucketLabel,
  formatBucketTick,
  formatCount,
  formatTimestamp,
  humanizeEnum,
  percentChange,
  useAnalyticsResource,
  useDashboardLayout,
  useDashboardRange,
  type ComparisonMode,
  type DashboardWidgetDef,
  type MetricGroupDef,
} from "../shared"

const ACTIVITY_METRICS = [
  { id: "all", label: "All activity" },
  { id: "references", label: "Injection" },
  { id: "reveals", label: "Reveal" },
  { id: "copies", label: "Copy" },
  { id: "denied", label: "Denied" },
] as const

type ActivityMetric = (typeof ACTIVITY_METRICS)[number]["id"]

/**
 * Standalone empty-state sentence per filter. The noun is authored, never
 * derived from the display label, and the disclosure note states the
 * recording boundary instead of implying a measured zero.
 */
function metricEmptyLabel(metric: ActivityMetric): string {
  switch (metric) {
    case "reveals":
      return "No reveal events recorded in this period. Disclosure recording starts with this version, so earlier activity does not appear here."
    case "copies":
      return "No copy events recorded in this period. Disclosure recording starts with this version, so earlier activity does not appear here."
    case "references":
      return "No injection events recorded in this period."
    case "denied":
      return "No denied events recorded in this period."
    default:
      return "No activity recorded in this period."
  }
}

function metricValue(bucket: SeriesBucket, metric: ActivityMetric): number {
  switch (metric) {
    case "reveals":
      return bucket.reveals
    case "copies":
      return bucket.copies
    case "references":
      return bucket.references
    case "denied":
      return bucket.denied
    default:
      return bucket.events + bucket.references
  }
}

const HEALTH_ORDER = [
  "expired",
  "rotation-due",
  "missing-required-field",
  "expiring",
  "rotation-due-soon",
  "never-referenced",
  "unused-in-period",
]

function healthRank(kind: string): number {
  const index = HEALTH_ORDER.indexOf(kind)
  return index === -1 ? HEALTH_ORDER.length : index
}

const CREDENTIAL_WIDGETS: DashboardWidgetDef[] = [
  { widgetId: "operation-distribution", title: "Operation distribution", description: "Recorded operation mix", telemetryHint: "Credential operations from retained events and executions" },
  { widgetId: "sources", title: "Access sources", description: "Where activity came from", telemetryHint: "Recorded request source; unattributed is separate" },
  { widgetId: "field-types", title: "Field types", description: "Fields by type", telemetryHint: "Field instances across active credentials" },
  { widgetId: "folders", title: "Folders", description: "Credentials by folder", telemetryHint: "Active credentials, including unfiled" },
  { widgetId: "tags", title: "Tags", description: "Associations by tag", telemetryHint: "Tag associations on active credentials" },
  { widgetId: "expiry", title: "Expiry", description: "When credentials expire", telemetryHint: "Active credentials by expiry bucket" },
  { widgetId: "rotation", title: "Rotation readiness", description: "Rotation intervals", telemetryHint: "Interval-based; never implies auto-rotation" },
  { widgetId: "most-accessed", title: "Most-accessed credentials", description: "Ranked usage", telemetryHint: "Top credentials by recorded references" },
  { widgetId: "calendar", title: "Activity calendar", description: "Daily activity", telemetryHint: "Recorded activity per UTC day" },
  { widgetId: "lifecycle", title: "Lifecycle", description: "Created, updated, deleted", telemetryHint: "Updates are snapshot-bounded" },
  { widgetId: "recent", title: "Recent activity", description: "Latest operations", telemetryHint: "Newest recorded operations in this period" },
]

const DEFAULT_WIDGET_ORDER = CREDENTIAL_WIDGETS.map((widget) => widget.widgetId)

function deltaHint(current: number, previous: number | undefined): string | undefined {
  const change = percentChange(current, previous ?? null)
  if (change == null) return undefined
  if (change === 0) return "same as previous period"
  return (change > 0 ? "+" : "") + change + "% vs previous period"
}

function distributionById(
  groups: Array<{
    id: string
    label: string
    unit: string
    truncated: boolean
    rows: Array<{ id: string; label: string; count: number; total: number; truncated: boolean }>
  }>,
  id: string,
) {
  return groups.find((group) => group.id === id)
}

/**
 * Credentials Dashboard.
 *
 * Answers one question at first glance: are credentials secure, organized,
 * and being accessed as expected? Current inventory and selected-period
 * activity are separate metric groups because only one of them changes with
 * the date range. Every figure is aggregated by the Rust analytics service
 * from this vault's protected records; no chart substitutes a placeholder.
 */
export function CredentialsDashboardScreen({
  service,
  vaultId,
  vaultLabel,
  onOpenCredential,
  onOpenUsage,
}: {
  service: DashboardService
  vaultId?: string
  vaultLabel?: string
  onOpenCredential?: (credentialId: string) => void
  /** Deep link into the Usage investigation surface, optionally seeded. */
  onOpenUsage?: (seed?: { credentialId?: string }) => void
}) {
  const { layout, update: updateLayout, reset: resetLayout } = useDashboardLayout(
    CREDENTIALS_LAYOUT_KEY,
    DEFAULT_WIDGET_ORDER,
  )
  const range = useDashboardRange(layout.defaultRange)
  const [metric, setMetric] = useState<ActivityMetric>("all")
  const [comparison, setComparison] = useState<ComparisonMode>("off")
  const [customizeOpen, setCustomizeOpen] = useState(false)
  const [recentQuery, setRecentQuery] = useState("")
  const [recentSelection, setRecentSelection] = useState<CredentialActivityRow | null>(null)
  const request = range.request
  const [refreshNonce, requestRefresh] = useVisibleRefresh()
  const resource = useAnalyticsResource(
    request ? () => service.credentialsDashboard({ ...request, vaultId }) : null,
    [service, vaultId, request?.since, request?.until, request?.bucket, refreshNonce],
  )
  const dashboard = resource.data
  const visibleWidgets = new Set(layout.order.filter((id) => !layout.hidden.includes(id)))

  const points = useMemo(
    () =>
      dashboard?.series.buckets.map((bucket) => ({
        start: bucket.start,
        label: formatBucketTick(bucket.start, bucket.label, dashboard.range.bucket),
        tooltipLabel: formatBucketLabel(bucket.start, bucket.label),
        value: metricValue(bucket, metric),
      })) ?? [],
    [dashboard, metric],
  )
  const metricTotal = points.reduce((sum, point) => sum + point.value, 0)
  const metricLabel = ACTIVITY_METRICS.find((entry) => entry.id === metric)?.label ?? "Activity"
  const activeMetricBuckets = points.filter((point) => point.value > 0).length
  const hasMetricTrend = activeMetricBuckets >= 2
  const showOperationDistribution =
    (dashboard?.distribution.filter((row) => row.count > 0).length ?? 0) > 1
  const health = useMemo(() => {
    if (!dashboard) return []
    return [...dashboard.health].sort(
      (left, right) =>
        healthRank(left.kind) - healthRank(right.kind) || left.name.localeCompare(right.name),
    )
  }, [dashboard])

  function refresh() {
    range.refresh()
    requestRefresh()
  }

  const requestLabel = (value: DashboardRequest | undefined) =>
    value ? value.since?.slice(0, 10) + " to " + value.until?.slice(0, 10) : "Select a valid period"

  const previous = dashboard?.series.previous
  const comparisonAvailable =
    previous != null &&
    (metric === "all" || metric === "references" || metric === "denied")
  const previousValue = previous
    ? metric === "denied"
      ? previous.denied
      : metric === "references"
        ? previous.references
        : previous.events + previous.references
    : null
  const comparisonDelta =
    previousValue != null ? percentChange(metricTotal, previousValue) : null

  const expiryRows = dashboard
    ? [
        { id: "expired", label: "Expired", count: dashboard.expiry.expired, total: dashboard.expiry.total, truncated: false },
        { id: "within7Days", label: "Within 7 days", count: dashboard.expiry.within7Days, total: dashboard.expiry.total, truncated: false },
        { id: "within30Days", label: "Within 30 days", count: dashboard.expiry.within30Days, total: dashboard.expiry.total, truncated: false },
        { id: "within90Days", label: "Within 90 days", count: dashboard.expiry.within90Days, total: dashboard.expiry.total, truncated: false },
        { id: "later", label: "Later", count: dashboard.expiry.later, total: dashboard.expiry.total, truncated: false },
        { id: "noExpiry", label: "No expiry", count: dashboard.expiry.noExpiry, total: dashboard.expiry.total, truncated: false },
      ].filter((row) => row.count > 0)
    : []
  const rotationRows = dashboard
    ? [
        { id: "overdue", label: "Overdue", count: dashboard.rotation.overdue, total: dashboard.rotation.total, truncated: false },
        { id: "dueSoon", label: "Due soon", count: dashboard.rotation.dueSoon, total: dashboard.rotation.total, truncated: false },
        { id: "current", label: "Current", count: dashboard.rotation.current, total: dashboard.rotation.total, truncated: false },
        { id: "noInterval", label: "No interval", count: dashboard.rotation.noInterval, total: dashboard.rotation.total, truncated: false },
      ].filter((row) => row.count > 0)
    : []
  const sourceRows = dashboard
    ? dashboard.sources.map((source) => ({
        id: source.id,
        label: source.label,
        count: source.executions,
        total: dashboard.series.totals.executions,
        truncated: false,
      }))
    : []
  const fieldTypes = dashboard ? distributionById(dashboard.distributions, "field-types") : undefined
  const folders = dashboard ? distributionById(dashboard.distributions, "folders") : undefined
  const tags = dashboard ? distributionById(dashboard.distributions, "tags") : undefined
  const hasLifecycle =
    dashboard?.lifecycle.buckets.some(
      (bucket) => bucket.created + bucket.updated + bucket.deleted > 0,
    ) ?? false

  const recentRows = useMemo(() => {
    if (!dashboard) return []
    const needle = recentQuery.trim().toLowerCase()
    if (!needle) return dashboard.recent
    return dashboard.recent.filter((row) =>
      [row.credentialName, row.credentialId, row.operation, row.source, row.result]
        .join(" ")
        .toLowerCase()
        .includes(needle),
    )
  }, [dashboard, recentQuery])

  const metricGroups: MetricGroupDef[] = dashboard
    ? [
        {
          id: "inventory",
          label: "Inventory · current vault state (does not change with the period)",
          metrics: [
            { id: "total", label: "Credentials", value: formatCount(dashboard.overview.totalCredentials), hint: "active" },
            { id: "notes", label: "Secure notes", value: formatCount(dashboard.overview.totalSecureNotes), hint: "active" },
            { id: "project", label: "Project-linked", value: formatCount(dashboard.overview.projectReferenced), hint: "used by environments" },
            { id: "unused", label: "No recorded usage", value: formatCount(dashboard.overview.noRecordedUsage), hint: "in retained executions" },
          ],
        },
        {
          id: "period",
          label: "Selected period · recorded activity",
          metrics: [
            {
              id: "accessed",
              label: "Accessed",
              value: formatCount(dashboard.overview.credentialsReferenced),
              hint: "distinct credentials touched",
              onSelect: onOpenUsage ? () => onOpenUsage() : undefined,
            },
            {
              id: "references",
              label: "Injections",
              value: formatCount(dashboard.overview.recordedReferences),
              hint: deltaHint(dashboard.series.totals.references, previous?.references) ?? "credential references delivered",
              spark: dashboard.series.buckets.map((bucket) => bucket.references),
              sparkLabel: "Credential references per bucket",
              onSelect: onOpenUsage ? () => onOpenUsage() : undefined,
            },
            {
              id: "events",
              label: "Activity events",
              value: formatCount(dashboard.series.totals.events),
              hint: "recorded usage events",
              spark: dashboard.series.buckets.map((bucket) => bucket.events),
              sparkLabel: "Recorded events per bucket",
            },
            {
              id: "denied",
              label: "Denied attempts",
              value: formatCount(dashboard.overview.recordedDeniedAttempts),
              hint: "recorded denied executions",
              tone: dashboard.overview.recordedDeniedAttempts > 0 ? "attention" : "default",
              onSelect: onOpenUsage ? () => onOpenUsage() : undefined,
            },
            {
              id: "reveals",
              label: "Reveals",
              value: formatCount(dashboard.series.buckets.reduce((sum, bucket) => sum + bucket.reveals, 0)),
              hint: "values disclosed",
              spark: dashboard.series.buckets.map((bucket) => bucket.reveals),
              sparkLabel: "Reveals per bucket",
            },
            {
              id: "copies",
              label: "Copies",
              value: formatCount(dashboard.series.buckets.reduce((sum, bucket) => sum + bucket.copies, 0)),
              hint: "values copied",
              spark: dashboard.series.buckets.map((bucket) => bucket.copies),
              sparkLabel: "Copies per bucket",
            },
          ],
        },
      ]
    : []

  const concerns = dashboard
    ? [
        {
          id: "expired",
          label: "Expired",
          count: dashboard.expiry.expired,
          onSelect: () => document.getElementById("credential-widget-expiry")?.scrollIntoView({ block: "start" }),
        },
        {
          id: "expiring",
          label: "Expiring ≤ 30 days",
          count: dashboard.expiry.within7Days + dashboard.expiry.within30Days,
          onSelect: () => document.getElementById("credential-widget-expiry")?.scrollIntoView({ block: "start" }),
        },
        {
          id: "rotation",
          label: "Rotation overdue",
          count: dashboard.rotation.overdue,
          onSelect: () => document.getElementById("credential-widget-rotation")?.scrollIntoView({ block: "start" }),
        },
        {
          id: "denied",
          label: "Denied attempts",
          count: dashboard.overview.recordedDeniedAttempts,
          onSelect: onOpenUsage ? () => onOpenUsage() : undefined,
        },
        {
          id: "findings",
          label: "Credentials with findings",
          count: dashboard.overview.attention,
          onSelect: () => document.getElementById("credential-security-findings")?.scrollIntoView({ block: "start" }),
        },
      ].filter((concern) => concern.count > 0)
    : []

  const renderWidget = (widgetId: string) => {
    if (!dashboard) return null
    switch (widgetId) {
      case "operation-distribution":
        return showOperationDistribution ? (
          <ChartFrame
            key={widgetId}
            title="Operation distribution"
            description="Recorded credential operation mix from retained events and executions."
          >
            <DistributionBar
              rows={dashboard.distribution}
              colors={OPERATION_COLORS}
              unit="operations"
              unitSingular="operation"
              ariaLabel="Recorded credential operations"
            />
          </ChartFrame>
        ) : null
      case "most-accessed":
        return (
          <ChartFrame
            key={widgetId}
            title="Most-accessed credentials"
            description="Ranked by credential references recorded in this period. Select a row to open the credential."
          >
            {dashboard.ranking.length === 0 ? (
              <EmptyAnalytics
                title="No credential references"
                description="No managed execution delivered a credential reference in this period."
              />
            ) : (
              <ul className="grid gap-1">
                {dashboard.ranking.map((row) => (
                  <li key={row.credentialId} className="min-w-0 border-b py-1 text-xs last:border-0">
                    <button
                      type="button"
                      disabled={!onOpenCredential}
                      onClick={() => onOpenCredential?.(row.credentialId)}
                      className="flex w-full min-w-0 items-baseline justify-between gap-2 rounded-xs px-1 text-left transition-colors hover:bg-hover focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:outline-none disabled:cursor-default disabled:hover:bg-transparent motion-reduce:transition-none"
                    >
                      <span className="min-w-0 truncate font-medium">{row.name}</span>
                      <span className="shrink-0 font-mono text-muted-foreground tabular-nums">
                        {formatCount(row.references)} refs · {row.projects} projects
                      </span>
                    </button>
                    <span className="block px-1 text-muted-foreground">
                      {row.lastRecordedAt ? formatTimestamp(row.lastRecordedAt) : "Not recorded"}
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </ChartFrame>
        )
      case "sources":
        return (
          <ChartFrame
            key={widgetId}
            title="Access sources"
            description="Recorded request source for credential-bearing executions in this period. Work with no recorded source stays in Unattributed."
          >
            {sourceRows.length === 0 || dashboard.series.totals.executions === 0 ? (
              <EmptyAnalytics
                title="No recorded sources"
                description="No managed execution was recorded in this period, so no source can be attributed."
              />
            ) : (
              <DistributionBar
                rows={sourceRows}
                unit="executions"
                unitSingular="execution"
                total={dashboard.series.totals.executions}
                ariaLabel="Executions by recorded source"
              />
            )}
          </ChartFrame>
        )
      case "field-types":
        return fieldTypes ? (
          <ChartFrame
            key={widgetId}
            title="Field types"
            description="Field instances across active credentials. One credential can contribute several fields."
          >
            <DistributionRowsChart
              rows={fieldTypes.rows}
              unit={fieldTypes.unit}
              total={fieldTypes.rows[0]?.total ?? 0}
              truncated={fieldTypes.truncated}
              ariaLabel="Credential fields by type"
            />
          </ChartFrame>
        ) : null
      case "folders":
        return folders ? (
          <ChartFrame
            key={widgetId}
            title="Folders"
            description="Active credentials by folder, including unfiled. Folder membership is organization only."
          >
            <DistributionRowsChart
              rows={folders.rows}
              unit={folders.unit}
              total={folders.rows[0]?.total ?? 0}
              truncated={folders.truncated}
              ariaLabel="Active credentials by folder"
            />
          </ChartFrame>
        ) : null
      case "tags":
        return tags ? (
          <ChartFrame
            key={widgetId}
            title="Tags"
            description="Tag associations on active credentials. A credential can carry several tags."
          >
            <DistributionRowsChart
              rows={tags.rows}
              unit={tags.unit}
              total={tags.rows[0]?.total ?? 0}
              truncated={tags.truncated}
              ariaLabel="Tag associations"
            />
          </ChartFrame>
        ) : null
      case "expiry":
        return (
          <div key={widgetId} id="credential-widget-expiry" className="min-w-0">
            <ChartFrame
              title="Expiry"
              description="Active credentials by expiry. This is inventory state, not period activity."
            >
              {expiryRows.length === 0 ? (
                <EmptyAnalytics title="No active credentials" description="Expiry buckets appear once credentials exist." />
              ) : (
                <DistributionBar
                  rows={expiryRows}
                  unit="credentials"
                  unitSingular="credential"
                  total={dashboard.expiry.total}
                  ariaLabel="Active credentials by expiry bucket"
                />
              )}
            </ChartFrame>
          </div>
        )
      case "rotation":
        return (
          <div key={widgetId} id="credential-widget-rotation" className="min-w-0">
            <ChartFrame
              title="Rotation readiness"
              description={
                dashboard.rotation.intervalBased
                  ? "Interval-based readiness from recorded rotation dates. Trvaru does not rotate secrets automatically."
                  : "No recorded rotation dates yet, so readiness is measured from credential creation. Trvaru does not rotate secrets automatically."
              }
            >
              {rotationRows.length === 0 ? (
                <EmptyAnalytics title="No active credentials" description="Rotation buckets appear once credentials exist." />
              ) : (
                <DistributionBar
                  rows={rotationRows}
                  unit="credentials"
                  unitSingular="credential"
                  total={dashboard.rotation.total}
                  ariaLabel="Rotation readiness"
                />
              )}
            </ChartFrame>
          </div>
        )
      case "lifecycle":
        return (
          <ChartFrame
            key={widgetId}
            title="Lifecycle"
            description={`Created, updated, and deleted credentials per bucket. Times in ${displayZoneName()}. Updates come from retained history snapshots and are bounded.`}
          >
            {hasLifecycle ? (
              <TimeSeriesChart
                points={dashboard.lifecycle.buckets.map((bucket) => ({
                  start: bucket.start,
                  label: formatBucketTick(bucket.start, bucket.label, dashboard.range.bucket),
                  tooltipLabel: formatBucketLabel(bucket.start, bucket.label),
                  created: bucket.created,
                  updated: bucket.updated,
                  deleted: bucket.deleted,
                }))}
                series={[
                  { id: "created", label: "Created", color: SEMANTIC_COLORS.recorded },
                  { id: "updated", label: "Updated", color: SEMANTIC_COLORS.secondary },
                  { id: "deleted", label: "Deleted", color: SEMANTIC_COLORS.denied },
                ]}
                kind="bar"
                stacked
                height={200}
                xKey="start"
                ariaLabel="Credential lifecycle per bucket"
              />
            ) : (
              <EmptyAnalytics title="No lifecycle events in this period" description="No credential was created, updated, or deleted inside the selected period." />
            )}
          </ChartFrame>
        )
      case "calendar":
        return (
          <ChartFrame
            key={widgetId}
            title="Activity calendar"
            description={
              dashboard.range.bucket === "hour"
                ? "Recorded activity per hour in this period, one row per UTC day."
                : "Recorded credential activity per UTC day in this period."
            }
          >
            {dashboard.range.bucket === "hour" ? (
              <HourlyActivityHeatmap buckets={dashboard.series.buckets} />
            ) : (
              <ActivityHeatmap heatmap={dashboard.heatmap} range={dashboard.range} />
            )}
          </ChartFrame>
        )
      case "recent":
        return (
          <ChartFrame
            key={widgetId}
            className="@min-[62rem]:col-span-2"
            title="Recent activity"
            description="Latest recorded credential operations and executions in this period, newest first."
            actions={
              <div className="flex flex-wrap items-center gap-2">
                <div className="relative w-48 max-w-full">
                  <Search className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-muted-foreground" />
                  <Input
                    aria-label="Search recent credential activity"
                    placeholder="Search activity"
                    iconStart
                    compact
                    value={recentQuery}
                    onChange={(event) => setRecentQuery(event.target.value)}
                  />
                </div>
                {onOpenUsage ? (
                  <Button type="button" variant="ghost" size="sm" onClick={() => onOpenUsage()}>
                    Open in Usage
                  </Button>
                ) : null}
              </div>
            }
          >
            <CredentialActivityTable
              rows={recentRows}
              onOpenRow={setRecentSelection}
              emptyTitle={recentQuery ? "No activity matches this search" : "No recent activity"}
              emptyDescription={
                recentQuery
                  ? "Clear the search to see the recorded operations."
                  : "No credential activity was recorded in this period."
              }
            />
          </ChartFrame>
        )
      default:
        return null
    }
  }

  return (
    <TooltipProvider>
      <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-x-clip overflow-y-auto">
        <DashboardHeader
          title="Credentials dashboard"
          description="Recorded access, delivery, and credential health for this vault."
          vaultLabel={vaultLabel}
          updatedAt={dashboard?.generatedAt ?? null}
          refreshing={resource.loading}
          onRefresh={refresh}
        >
          <DashboardToolbar>
            <DashboardRangeFilter
              preset={range.preset}
              onPresetChange={range.setPreset}
              custom={range.custom}
              onCustomChange={range.setCustom}
            />
            <ComparisonSelector
              value={comparison}
              onChange={setComparison}
              disabled={!comparisonAvailable}
              disabledReason="The engine reports a previous equal-length period only for total activity, injections, and denials."
            />
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => setCustomizeOpen(true)}
              aria-label="Customize dashboard"
            >
              <Settings2 className="size-3.5" aria-hidden="true" />
              Customize
            </Button>
            <p className="pb-1 text-xs text-muted-foreground tabular-nums">{requestLabel(request)}</p>
          </DashboardToolbar>
        </DashboardHeader>

        <DashboardCustomizeDialog
          open={customizeOpen}
          onOpenChange={setCustomizeOpen}
          widgets={CREDENTIAL_WIDGETS}
          layout={layout}
          onChange={updateLayout}
          onReset={resetLayout}
          title="Customize credentials dashboard"
        />

        <DetailDrawer
          open={recentSelection !== null}
          onOpenChange={(open) => {
            if (!open) setRecentSelection(null)
          }}
          title={recentSelection?.credentialName ?? recentSelection?.credentialId ?? "Vault-wide activity"}
          description={recentSelection ? formatTimestamp(recentSelection.timestamp) : undefined}
        >
          {recentSelection ? (
            <>
              <DetailList columns={2}>
                <DetailItem label="Timestamp" mono value={formatTimestamp(recentSelection.timestamp)} />
                <DetailItem label="Operation" value={humanizeEnum(recentSelection.operation)} />
                <DetailItem label="Source" value={humanizeEnum(recentSelection.source)} />
                <DetailItem
                  label="Result"
                  value={
                    <Badge variant={recordedOutcomeVariant(recentSelection.result)}>
                      {humanizeEnum(recentSelection.result)}
                    </Badge>
                  }
                />
                <DetailItem
                  label="Credential"
                  mono
                  value={recentSelection.credentialName ?? recentSelection.credentialId ?? "Vault-wide"}
                />
              </DetailList>
              <p className="text-xs text-muted-foreground">
                Analytics records carry counts, labels, and timestamps only. No secret value is
                stored in them or shown here.
              </p>
            </>
          ) : null}
        </DetailDrawer>

        <PageBody>
          {resource.error ? (
            <DashboardErrorState message={resource.error} onRetry={resource.reload} />
          ) : null}

          {!dashboard ? (
            resource.loading ? (
              <DashboardLoadingSkeleton label="Loading credentials dashboard" rows={4} />
            ) : resource.error ? null : (
              <EmptyAnalytics
                title="No dashboard data"
                description="The analytics service returned no records for this vault yet."
              />
            )
          ) : (
            <>
              <MetricStrip groups={metricGroups} columns={6} />

              <ChartFrame
                title="Access activity"
                description={
                  dashboard.range.bucket === "hour"
                    ? `Recorded credential activity per hour in the selected period. Times in ${displayZoneName()}.`
                    : `Recorded credential activity per day in the selected period. Times in ${displayZoneName()}.`
                }
                actions={
                  <div className="flex flex-wrap items-end gap-2">
                    <Select value={metric} onValueChange={(value) => setMetric(value as ActivityMetric)}>
                      <SelectTrigger size="sm" className="w-40 max-w-full min-w-0" aria-label="Activity metric">
                        <SelectValue>{metricLabel}</SelectValue>
                      </SelectTrigger>
                      <SelectContent>
                        {ACTIVITY_METRICS.map((entry) => (
                          <SelectItem key={entry.id} value={entry.id}>
                            {entry.label}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  </div>
                }
                footer={
                  comparison === "previous" && comparisonAvailable && previousValue != null ? (
                    <p className="tabular-nums">
                      Previous period: {formatCount(previousValue)} ·{" "}
                      {comparisonDelta == null
                        ? "no percentage is shown against zero"
                        : (comparisonDelta > 0 ? "+" : "") + comparisonDelta + "% vs this period"}
                    </p>
                  ) : undefined
                }
              >
                {hasMetricTrend ? (
                  <TimeSeriesChart
                    points={points}
                    series={[
                      {
                        id: "value",
                        label: metricLabel,
                        color: metric === "denied" ? SEMANTIC_COLORS.denied : SEMANTIC_COLORS.recorded,
                      },
                    ]}
                    kind="area"
                    height={220}
                    xKey="start"
                    valueFormatter={formatCount}
                    ariaLabel={`${metricLabel} per bucket in the selected period`}
                  />
                ) : (
                  <EmptyAnalytics
                    title="Not enough activity for a trend"
                    description={metricEmptyLabel(metric)}
                  />
                )}
              </ChartFrame>

              <section className="grid min-w-0 gap-(--spacing-section)" aria-labelledby="credential-security-heading">
                <SectionHeading
                  id="credential-security-heading"
                  title="Security overview"
                  description="Recorded conditions from credential metadata and retained records. No risk score is synthesized, and no secret value is read."
                  actions={
                    onOpenUsage ? (
                      <Button type="button" variant="ghost" size="sm" onClick={() => onOpenUsage()}>
                        Open in Usage
                      </Button>
                    ) : undefined
                  }
                />
                {concerns.length === 0 ? (
                  <p className="flex items-center gap-2 text-xs text-muted-foreground">
                    <ShieldCheck className="size-4 text-status-allowed" aria-hidden="true" />
                    No expired, expiring, overdue-rotation, denied, or finding-level condition is
                    recorded for this vault.
                  </p>
                ) : (
                  <ul className="flex flex-wrap gap-2">
                    {concerns.map((concern) => (
                      <li key={concern.id}>
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          disabled={!concern.onSelect}
                          onClick={concern.onSelect}
                        >
                          {concern.label}
                          <span className="font-mono font-medium tabular-nums">
                            {formatCount(concern.count)}
                          </span>
                        </Button>
                      </li>
                    ))}
                  </ul>
                )}
                <div id="credential-security-findings" className="min-w-0">
                  <CredentialHealthFindings
                    findings={health}
                    groups={CREDENTIAL_HEALTH_GROUPS}
                    onOpen={onOpenCredential}
                  />
                </div>
              </section>

              <section className="grid min-w-0 gap-(--spacing-section)" aria-labelledby="credential-breakdown-heading">
                <SectionHeading
                  id="credential-breakdown-heading"
                  title="Inventory and activity breakdown"
                  description="Current distribution of the vault's credentials plus recorded operation mix. Each panel states its own denominator."
                />
                <div className="grid min-w-0 gap-3 @min-[62rem]:grid-cols-3">
                  {layout.order
                    .filter((widgetId) => visibleWidgets.has(widgetId))
                    .map((widgetId) => renderWidget(widgetId))}
                </div>
              </section>

              <DashboardCoverage coverage={dashboard.coverage} />
            </>
          )}
        </PageBody>
      </div>
    </TooltipProvider>
  )
}
