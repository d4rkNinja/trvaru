import { useState } from "react"

import { act, render, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import type { CredentialService } from "@/features/credentials/service"
import type {
  EnvironmentDetails,
  EnvironmentSummary,
  EnvironmentVariable,
  ProjectSummary,
  ProjectsService,
} from "../service"
import { ProjectsScreen } from "./ProjectsScreen"

const NOW = "2026-01-01T00:00:00.000Z"
const project: ProjectSummary = {
  id: "project_1",
  vaultId: "vault_1",
  name: "Backend",
  description: "Backend services",
  defaultEnvironmentId: "env_dev",
  environmentCount: 2,
  variableCount: 1,
  revision: 1,
  createdAt: NOW,
  updatedAt: NOW,
}
const dev: EnvironmentSummary = {
  id: "env_dev",
  projectId: project.id,
  vaultId: project.vaultId,
  name: "dev",
  variableCount: 1,
  sensitiveCount: 1,
  revision: 1,
  createdAt: NOW,
  updatedAt: NOW,
  isDefault: true,
}
const prod: EnvironmentSummary = {
  ...dev,
  id: "env_prod",
  name: "prod",
  isDefault: false,
  variableCount: 0,
  sensitiveCount: 0,
}
const variable: EnvironmentVariable = {
  id: "var_1",
  name: "API_TOKEN",
  sourceKind: "credentialReference",
  credentialId: "item_1",
  fieldKey: "value",
  sensitive: true,
  required: true,
  revision: 1,
  createdAt: NOW,
  updatedAt: NOW,
  empty: false,
}

function environmentDetails(environment: EnvironmentSummary, variables: EnvironmentVariable[]): EnvironmentDetails {
  return { environment, variables, revisionHistory: ["rev-1"] }
}

function makeService(overrides: Partial<ProjectsService> = {}): ProjectsService {
  return {
    isBackendAvailable: () => true,
    listProjects: vi.fn(async () => [project]),
    getProject: vi.fn(async () => ({ project, environments: [dev, prod] })),
    getEnvironment: vi.fn(async (_project: string, name: string) =>
      name === "prod" ? environmentDetails(prod, []) : environmentDetails(dev, [variable]),
    ),
    listExecutions: vi.fn(async () => []),
    validateEnvironment: vi.fn(async (_project: string, name: string) => ({
      environmentId: name === "prod" ? prod.id : dev.id,
      valid: name !== "dev",
      issues:
        name === "dev"
          ? [{ variableName: "API_TOKEN", code: "missing-credential", message: "The referenced credential no longer exists.", severity: "error" }]
          : [],
    })),
    ...overrides,
  } as unknown as ProjectsService
}

function credentialSummary(id: string, name: string) {
  return {
    id,
    vaultId: project.vaultId,
    name,
    templateId: "login",
    tags: [],
    tagIds: [],
    createdAt: NOW,
    updatedAt: NOW,
    revision: 1,
  }
}

function makeCredentialService(overrides: Partial<CredentialService> = {}): CredentialService {
  return {
    metadata: vi.fn(async ({ reference }: { reference: { id: string } }) =>
      credentialSummary(reference.id, `Credential ${reference.id}`),
    ),
    ...overrides,
  } as unknown as CredentialService
}

function renderProjects(
  service: ProjectsService,
  projects: ProjectSummary[] = [project],
  credentials: CredentialService = makeCredentialService(),
  onOpenUsage?: (projectId: string) => void,
) {
  return render(
    <ProjectsScreen
      service={service}
      credentialService={credentials}
      projects={projects}
      onProjectsChanged={vi.fn()}
      selectedProject="Backend"
      onSelectProject={vi.fn()}
      onOpenUsage={onOpenUsage}
    />,
  )
}

describe("projects workspace screen", () => {
  it("does not reopen a closed New project dialog after switching views", async () => {
    const user = userEvent.setup()
    function Harness() {
      const [signal, setSignal] = useState(0)
      const [shown, setShown] = useState(true)
      return (
        <>
          <button type="button" onClick={() => setSignal((value) => value + 1)}>
            request create
          </button>
          <button type="button" onClick={() => setShown((value) => !value)}>
            toggle projects
          </button>
          {shown ? (
            <ProjectsScreen
              service={makeService()}
              credentialService={makeCredentialService()}
              projects={[project]}
              onProjectsChanged={vi.fn()}
              selectedProject="Backend"
              onSelectProject={vi.fn()}
              createProjectSignal={signal}
              onConsumeCreateProjectSignal={() => setSignal(0)}
            />
          ) : null}
        </>
      )
    }
    render(<Harness />)
    await screen.findByText("API_TOKEN")
    await user.click(screen.getByRole("button", { name: "request create" }))
    expect(await screen.findByRole("heading", { name: "New project" })).toBeInTheDocument()
    await user.click(screen.getByRole("button", { name: "Cancel" }))
    await waitFor(() =>
      expect(screen.queryByRole("heading", { name: "New project" })).not.toBeInTheDocument(),
    )

    // Leaving Projects unmounts the screen; coming back must not replay the
    // already-opened request and reopen the dialog the operator closed.
    await user.click(screen.getByRole("button", { name: "toggle projects" }))
    await user.click(screen.getByRole("button", { name: "toggle projects" }))
    await screen.findByText("API_TOKEN")
    expect(screen.queryByRole("heading", { name: "New project" })).not.toBeInTheDocument()
  })

  it("loads the selected project, default environment, variables and broken-reference status", async () => {
    const metadata = vi.fn(async () => credentialSummary("item_1", "Router admin"))
    renderProjects(makeService(), [project], makeCredentialService({ metadata }))
    expect(await screen.findByText("API_TOKEN")).toBeInTheDocument()
    expect(screen.getByRole("heading", { name: "Backend" })).toBeInTheDocument()
    expect(screen.getByRole("tab", { name: /dev/ })).toHaveAttribute("aria-selected", "true")
    expect(screen.getByText("broken reference")).toBeInTheDocument()
    // Source metadata only: the resolved name is shown, never the internal id
    // or a secret.
    expect(await screen.findByText("Router admin")).toBeInTheDocument()
    expect(metadata).toHaveBeenCalledWith({ reference: { id: "item_1" } })
    expect(screen.queryByText("item_1")).not.toBeInTheDocument()
    expect(screen.queryByText(/secret-canary/)).not.toBeInTheDocument()
  })

  it("resolves a reference beyond the first list page and shares it with the dependency summary", async () => {
    const user = userEvent.setup()
    const beyond = { ...variable, credentialId: "item_106" }
    const metadata = vi.fn<CredentialService["metadata"]>(async ({ reference }) =>
      credentialSummary("id" in reference ? reference.id : "item_106", "ZZ Reference"),
    )
    const list = vi.fn(async () => ({ items: [], total: 106, offset: 0, limit: 100 }))
    renderProjects(
      makeService({
        getEnvironment: vi.fn(async () => environmentDetails(dev, [beyond])),
        validateEnvironment: vi.fn(async () => ({ environmentId: dev.id, valid: true, issues: [] })),
      }),
      [project],
      makeCredentialService({ metadata, list }),
    )
    expect(await screen.findByText("ZZ Reference")).toBeInTheDocument()
    // The id is resolved directly; the first alphabetical page is never read.
    expect(metadata).toHaveBeenCalledWith({ reference: { id: "item_106" } })
    expect(list).not.toHaveBeenCalled()

    await user.click(screen.getByRole("tab", { name: "Overview" }))
    const dependencies = await screen.findByRole("region", { name: "Dependencies in dev" })
    expect(within(dependencies).getByText("ZZ Reference")).toBeInTheDocument()
    expect(within(dependencies).queryByText("item_106")).not.toBeInTheDocument()
  })

  it("opens Runtime Activity from the history preview with the active project", async () => {
    const user = userEvent.setup()
    const onOpenUsage = vi.fn()
    renderProjects(makeService(), [project], makeCredentialService(), onOpenUsage)
    await screen.findByText("API_TOKEN")
    await user.click(screen.getByRole("tab", { name: "Execution history" }))
    expect(await screen.findByText("Latest 50 runs")).toBeInTheDocument()
    await user.click(screen.getByRole("button", { name: /Open full history in Runtime Activity/ }))
    expect(onOpenUsage).toHaveBeenCalledWith("project_1")
  })

  it("shows an unavailable reference instead of an internal id when metadata lookup fails", async () => {
    const metadata = vi.fn(async () => {
      throw new Error("not found")
    })
    renderProjects(makeService(), [project], makeCredentialService({ metadata }))
    expect(await screen.findByText("Unavailable reference")).toBeInTheDocument()
    expect(screen.queryByText("item_1")).not.toBeInTheDocument()
  })

  it("renders the saved project icon and color beside the project name", async () => {
    const marked: ProjectSummary = { ...project, icon: "server", color: "#2563eb" }
    renderProjects(
      makeService({
        getProject: vi.fn(async () => ({ project: marked, environments: [dev, prod] })),
      }),
      [marked],
    )
    await screen.findByText("API_TOKEN")

    // One identity glyph remains in the selected project header: the
    // catalog icon rendered as a glyph (never the raw "server" text),
    // tinted by the stored color.
    expect(screen.queryByText("server")).not.toBeInTheDocument()
    const header = screen.getByRole("heading", { name: "Backend" }).closest("div")
    expect(header?.querySelector("svg.lucide-server")).not.toBeNull()
  })

  it("switches environments from the backend tab list", async () => {
    const service = makeService()
    const user = userEvent.setup()
    renderProjects(service)
    await screen.findByText("API_TOKEN")
    await user.click(screen.getByRole("tab", { name: /prod/ }))
    await waitFor(() => expect(service.getEnvironment).toHaveBeenCalledWith("Backend", "prod"))
    expect(await screen.findByText("No variables in this environment")).toBeInTheDocument()
  })

  it("keeps one Add variable action in the environment header", async () => {
    const user = userEvent.setup()
    renderProjects(makeService())
    await screen.findByText("API_TOKEN")

    await user.click(screen.getByRole("button", { name: "More environment actions" }))
    expect(await screen.findByRole("menuitem", { name: "Import .env" })).toBeInTheDocument()
    await user.keyboard("{Escape}")

    // The single Add variable action lives in the panel header next to the
    // environment selector, on both populated and empty environments.
    expect(screen.getByRole("button", { name: "Add variable" })).toBeInTheDocument()

    await user.click(screen.getByRole("tab", { name: /prod/ }))
    expect(await screen.findByText("No variables in this environment")).toBeInTheDocument()
    // The empty state keeps only the secondary import path: no second Add.
    expect(screen.getByRole("button", { name: "Import .env" })).toBeInTheDocument()
    expect(screen.getAllByRole("button", { name: "Add variable" })).toHaveLength(1)
  })

  it("falls back to the first environment when the active tab is not in the list", async () => {
    const service = makeService()
    const user = userEvent.setup()
    renderProjects(service)
    await screen.findByText("API_TOKEN")
    await user.click(screen.getByRole("tab", { name: /prod/ }))
    expect(await screen.findByText("No variables in this environment")).toBeInTheDocument()
    // Back to dev, then a second click on the already-active tab must keep
    // the panel mounted (regression: blank screen when re-opening the
    // active environment through the tab strip).
    await user.click(screen.getByRole("tab", { name: /dev/ }))
    expect(await screen.findByText("API_TOKEN")).toBeInTheDocument()
    await user.click(screen.getByRole("tab", { name: /dev/ }))
    expect(await screen.findByText("API_TOKEN")).toBeInTheDocument()
    // The environment panel specifically (project sections are tabpanels too).
    expect(document.getElementById("environment-panel")).toBeInTheDocument()
  })

  it("keeps the workspace mounted when an environment load fails", async () => {
    const service = makeService({
      getEnvironment: vi.fn(async (_project: string, name: string) => {
        if (name === "prod") throw new Error("environment unavailable")
        return environmentDetails(dev, [variable])
      }),
    })
    const user = userEvent.setup()
    renderProjects(service)
    await screen.findByText("API_TOKEN")
    await user.click(screen.getByRole("tab", { name: /prod/ }))
    expect(await screen.findByText("environment unavailable")).toBeInTheDocument()
    expect(screen.getByRole("heading", { name: "Backend" })).toBeInTheDocument()
    expect(screen.getByRole("tab", { name: /prod/ })).toBeInTheDocument()
  })

  it("filters the variable table by search and clears an empty result", async () => {
    const user = userEvent.setup()
    renderProjects(makeService())
    await screen.findByText("API_TOKEN")
    await user.type(screen.getByRole("textbox", { name: "Search variables" }), "missing")
    expect(screen.queryByText("API_TOKEN")).not.toBeInTheDocument()
    expect(screen.getByText("No variables match the current filters")).toBeInTheDocument()
    await user.click(screen.getByRole("button", { name: "Clear search and filters" }))
    expect(await screen.findByText("API_TOKEN")).toBeInTheDocument()
  })

  it("asks before discarding a dirty variable editor", async () => {
    const user = userEvent.setup()
    renderProjects(makeService())
    await screen.findByText("API_TOKEN")
    await user.click(screen.getByRole("button", { name: "Add variable" }))
    const dialog = await screen.findByRole("dialog", { name: "Add environment variable" })
    await user.type(within(dialog).getByLabelText("Name"), "NEW_VAR")
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }))
    expect(await screen.findByText("Discard unsaved changes?")).toBeInTheDocument()
    await user.click(screen.getByRole("button", { name: "Keep editing" }))
    expect(screen.getByRole("dialog", { name: "Add environment variable" })).toBeInTheDocument()
  })

  it("opens the reusable variable editor from the header action", async () => {
    const user = userEvent.setup()
    renderProjects(makeService())
    await screen.findByText("API_TOKEN")
    await user.click(screen.getByRole("button", { name: "Add variable" }))
    expect(await screen.findByRole("dialog", { name: "Add environment variable" })).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "Direct value" })).toHaveAttribute("aria-pressed", "true")
    expect(screen.getByRole("button", { name: "Credential reference" })).toHaveAttribute("aria-pressed", "false")
  })

  it("reports backend failures instead of showing fabricated rows", async () => {
    renderProjects(
      makeService({ getProject: vi.fn(async () => { throw new Error("backend offline") }) }),
    )
    expect(await screen.findByText("backend offline")).toBeInTheDocument()
    expect(screen.queryByText("API_TOKEN")).not.toBeInTheDocument()
  })

  it("ignores a late environment response after the operator switches environments", async () => {
    const user = userEvent.setup()
    let resolveDev: (details: EnvironmentDetails) => void = () => undefined
    const pendingDev = new Promise<EnvironmentDetails>((resolve) => {
      resolveDev = resolve
    })
    const prodVariable: EnvironmentVariable = {
      ...variable,
      id: "var_prod",
      name: "PROD_ONLY",
      credentialId: "item_2",
    }
    const service = makeService({
      getEnvironment: vi.fn((_project: string, name: string) =>
        name === "dev" ? pendingDev : Promise.resolve(environmentDetails(prod, [prodVariable])),
      ),
    })
    renderProjects(service)
    // The project load starts the deferred dev environment request.
    await waitFor(() => expect(service.getEnvironment).toHaveBeenCalledWith("Backend", "dev"))
    await user.click(screen.getByRole("tab", { name: /prod/ }))
    expect(await screen.findByText("PROD_ONLY")).toBeInTheDocument()

    // dev settles after prod: the stale response must not publish.
    await act(async () => {
      resolveDev(environmentDetails(dev, [variable]))
      await pendingDev
    })

    expect(screen.queryByText("API_TOKEN")).not.toBeInTheDocument()
    expect(screen.getByText("PROD_ONLY")).toBeInTheDocument()
    expect(screen.getByRole("tab", { name: /prod/ })).toHaveAttribute("aria-selected", "true")
  })

  it("retries a failed project load instead of staying stuck", async () => {
    const user = userEvent.setup()
    const getProject = vi
      .fn()
      .mockRejectedValueOnce(new Error("backend offline"))
      .mockResolvedValue({ project, environments: [dev, prod] })
    renderProjects(makeService({ getProject }))

    expect(await screen.findByText("backend offline")).toBeInTheDocument()
    await user.click(screen.getByRole("button", { name: "Retry" }))

    expect(await screen.findByText("API_TOKEN")).toBeInTheDocument()
    expect(getProject).toHaveBeenCalledTimes(2)
    expect(screen.queryByRole("button", { name: "Retry" })).not.toBeInTheDocument()
  })

  it("keeps the open environment when a refresh fails", async () => {
    const user = userEvent.setup()
    const getProject = vi
      .fn()
      .mockResolvedValueOnce({ project, environments: [dev, prod] })
      .mockRejectedValueOnce(new Error("refresh unavailable"))
    const service = makeService({
      getProject,
      removeVariable: vi.fn(async () => ({ vaultRevision: 2 })),
    })
    renderProjects(service)
    await screen.findByText("API_TOKEN")

    await user.click(screen.getByRole("button", { name: "Actions for API_TOKEN" }))
    await user.click(await screen.findByRole("menuitem", { name: "Remove" }))
    await user.click(await screen.findByRole("button", { name: "Remove variable" }))

    expect(await screen.findByText("refresh unavailable")).toBeInTheDocument()
    // Last known good selection survives the failed refresh.
    expect(screen.getByText("API_TOKEN")).toBeInTheDocument()
    expect(screen.getByRole("tab", { name: /dev/ })).toHaveAttribute("aria-selected", "true")
  })

  it("renders project counts once when the project has no description", async () => {
    const noDescription: ProjectSummary = { ...project, description: undefined }
    renderProjects(
      makeService({
        listProjects: vi.fn(async () => [noDescription]),
        getProject: vi.fn(async () => ({ project: noDescription, environments: [dev, prod] })),
      }),
      [noDescription],
    )
    const heading = await screen.findByRole("heading", { name: "Backend" })
    const block = heading.parentElement?.parentElement
    const text = block?.textContent ?? ""
    expect(text.split("2 environments").length - 1).toBe(1)
    expect(text.split("1 variable").length - 1).toBe(1)
  })
})
