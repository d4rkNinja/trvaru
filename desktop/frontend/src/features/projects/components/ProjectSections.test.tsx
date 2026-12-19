import { render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import type {
  EnvironmentSummary,
  ProjectsService,
  ProjectSummary,
  RunConfigurationSummary,
  UsageExecution,
} from "../service"
import { ExecutionHistorySection } from "./ExecutionHistorySection"
import { ProjectOverviewSection } from "./ProjectOverviewSection"
import { ProjectSettingsSection } from "./ProjectSettingsSection"
import { RunConfigurationsSection } from "./RunConfigurationsSection"

const project: ProjectSummary = {
  id: "project_1", vaultId: "vault_1", name: "Demo",
  workingDirectory: "apps/api",
  defaultEnvironmentId: "env_dev",
  environmentCount: 2, variableCount: 3, revision: 4,
  createdAt: "2026-01-01T00:00:00.000Z", updatedAt: "2026-01-02T00:00:00.000Z",
}

const environments: EnvironmentSummary[] = [
  {
    id: "env_dev", projectId: "project_1", vaultId: "vault_1", name: "dev",
    variableCount: 2, sensitiveCount: 1, revision: 1,
    createdAt: "2026-01-01T00:00:00.000Z", updatedAt: "2026-01-01T00:00:00.000Z", isDefault: true,
  },
  {
    id: "env_prod", projectId: "project_1", vaultId: "vault_1", name: "prod",
    workingDirectory: "apps/api",
    variableCount: 1, sensitiveCount: 1, revision: 2,
    createdAt: "2026-01-01T00:00:00.000Z", updatedAt: "2026-01-01T00:00:00.000Z", isDefault: false,
  },
]

const configuration: RunConfigurationSummary = {
  id: "runconfig_1", projectId: "project_1", vaultId: "vault_1", name: "Dev server",
  executable: "npm", arguments: ["run", "dev"], environments: ["dev"],
  isDefault: true, revision: 1,
  createdAt: "2026-01-01T00:00:00.000Z", updatedAt: "2026-01-01T00:00:00.000Z",
}

const execution: UsageExecution = {
  id: "exec_1", projectId: "project_1", projectName: "Demo",
  environmentNames: ["dev"], executable: "npm", status: "completed",
  requestedAt: "2026-01-01T00:00:00.000Z", durationMs: 120, exitCode: 0,
}

function makeService(overrides: Partial<ProjectsService> = {}): ProjectsService {
  return {
    isBackendAvailable: () => true,
    listRunConfigurations: vi.fn(async () => [configuration]),
    removeRunConfiguration: vi.fn(async () => ({ projectId: "project_1", runConfigurationId: "runconfig_1", runConfigurationRevision: 1, vaultRevision: 9 })),
    duplicateRunConfiguration: vi.fn(async () => ({ projectId: "project_1", runConfigurationId: "runconfig_2", runConfigurationRevision: 0, vaultRevision: 9 })),
    updateRunConfiguration: vi.fn(async () => ({ projectId: "project_1", runConfigurationId: "runconfig_1", runConfigurationRevision: 2, vaultRevision: 9 })),
    listExecutions: vi.fn(async () => [execution]),
    getProjectRoot: vi.fn(async () => ({ projectId: "project_1", path: "/work/demo" })),
    setProjectRoot: vi.fn(async (_project: string, path: string) => ({ projectId: "project_1", path })),
    clearProjectRoot: vi.fn(async () => ({ projectId: "project_1" })),
    pickProjectDirectory: vi.fn(async () => "/work/picked"),
    updateProject: vi.fn(async () => ({ projectId: "project_1", projectRevision: 5, vaultRevision: 9 })),
    setDefaultEnvironment: vi.fn(async () => ({ projectId: "project_1", projectRevision: 5, vaultRevision: 9 })),
    ...overrides,
  } as unknown as ProjectsService
}

describe("run configurations section", () => {
  it("lists configurations and runs one through the callback", async () => {
    const onRunConfiguration = vi.fn()
    const user = userEvent.setup()
    render(
      <RunConfigurationsSection
        service={makeService()}
        project="Demo"
        environments={environments}
        onRunConfiguration={onRunConfiguration}
      />,
    )
    expect(await screen.findByText("Dev server")).toBeInTheDocument()
    expect(screen.getByText("Default")).toBeInTheDocument()
    await user.click(screen.getByRole("button", { name: "Run" }))
    expect(onRunConfiguration).toHaveBeenCalledWith(configuration)
  })
})

describe("execution history section", () => {
  it("renders recorded executions from the engine", async () => {
    render(
      <ExecutionHistorySection
        service={makeService()}
        projectId="project_1"
        onOpenUsage={vi.fn()}
      />,
    )
    expect(await screen.findByText("completed")).toBeInTheDocument()
    expect(screen.getByText("120 ms")).toBeInTheDocument()
  })

  it("labels the 50-run preview and hands the project to Runtime Activity", async () => {
    const user = userEvent.setup()
    const onOpenUsage = vi.fn()
    const service = makeService()
    render(
      <ExecutionHistorySection
        service={service}
        projectId="project_1"
        onOpenUsage={onOpenUsage}
      />,
    )
    expect(await screen.findByText("completed")).toBeInTheDocument()
    expect(screen.getByText("Latest 50 runs")).toBeInTheDocument()
    expect(service.listExecutions).toHaveBeenCalledWith({ projectId: "project_1", limit: 50 })
    await user.click(screen.getByRole("button", { name: /Open full history in Runtime Activity/ }))
    expect(onOpenUsage).toHaveBeenCalledTimes(1)
  })
})

describe("project overview section", () => {
  it("shows engine counts, segment, and local root without inventing data", async () => {
    render(
      <ProjectOverviewSection
        project={project}
        environments={environments}
        environmentDetails={null}
        projectRoot="/work/demo"
      />,
    )
    expect(screen.getAllByText("apps/api").length).toBeGreaterThan(0)
    expect(screen.getByText("/work/demo")).toBeInTheDocument()
    expect(screen.getAllByText("dev").length).toBeGreaterThan(0)
  })

  it("lays out environments, project metadata, and technical ids in reading order", async () => {
    const user = userEvent.setup()
    render(
      <ProjectOverviewSection
        project={project}
        environments={environments}
        environmentDetails={null}
        projectRoot="/work/demo"
      />,
    )
    // No repeated project title: the page header already names it.
    expect(screen.queryByRole("heading", { name: "Demo" })).not.toBeInTheDocument()
    // Main column lists environments with counts; secondary names the
    // machine root; ids hide under Technical details.
    expect(screen.getByRole("heading", { name: "Environments (2)" })).toBeInTheDocument()
    expect(screen.getByText("Machine-local root")).toBeInTheDocument()
    expect(screen.queryByText("project_1")).not.toBeInTheDocument()
    await user.click(screen.getByText("Technical details"))
    expect(screen.getByText("project_1")).toBeInTheDocument()
  })
})

describe("project settings section", () => {
  it("saves and clears the portable segment through updateProject", async () => {
    const service = makeService()
    const user = userEvent.setup()
    render(
      <ProjectSettingsSection
        service={service}
        project={project}
        environments={environments}
        onEditProject={vi.fn()}
        onRemoveProject={vi.fn()}
        onChanged={vi.fn()}
      />,
    )
    const segment = screen.getByLabelText("Project segment")
    await user.clear(segment)
    await user.click(screen.getByRole("button", { name: "Save segment" }))
    expect(service.updateProject).toHaveBeenCalledWith("Demo", { clearWorkingDirectory: true })
  })

  it("saves a manually entered machine-local root", async () => {
    const service = makeService()
    const user = userEvent.setup()
    render(
      <ProjectSettingsSection
        service={service}
        project={project}
        environments={environments}
        onEditProject={vi.fn()}
        onRemoveProject={vi.fn()}
        onChanged={vi.fn()}
      />,
    )
    await user.type(screen.getByLabelText("Absolute path"), "/work/other")
    await user.click(screen.getByRole("button", { name: "Save path" }))
    expect(service.setProjectRoot).toHaveBeenCalledWith("Demo", "/work/other")
  })
})
